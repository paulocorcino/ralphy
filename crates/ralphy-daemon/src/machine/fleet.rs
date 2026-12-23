//! The meter of the local fleet (ADR-0107 D1, D10, D11): while a page reads
//! the meter, each peer of the store is held on the shared peer subscription,
//! and the peers' entries join the local one.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::watch;
use tokio::time::Interval;

use super::wire::{Entry, State, LOCAL};
use crate::peer::client::SelfRef;
use crate::peer::subscription::{
    PeerState, PeerSubscriptions, SharedKind, SubscriptionHold, Timing,
};
use crate::peer::{read_peer_store, PeerDescriptor};
use crate::protocol::Command;

/// How often a reader reads the peer store again.
const REREAD_EVERY: Duration = Duration::from_secs(30);

/// The open a main daemon sends: the peer's own machine only, so two daemons
/// that are peers of each other never loop.
fn own_meter() -> Value {
    serde_json::json!({ "level": "meter", "own": true })
}

/// The peers of this daemon's store, and their shared subscriptions.
#[derive(Debug)]
pub(crate) struct Fleet {
    peers_dir: PathBuf,
    subscriptions: Arc<PeerSubscriptions>,
}

impl Fleet {
    pub(crate) fn new(peers_dir: PathBuf, me: SelfRef<'_>) -> Self {
        Self {
            peers_dir,
            subscriptions: PeerSubscriptions::new(me, Timing::PRODUCTION),
        }
    }

    /// Holds `payload` on the shared subscription of the peer `daemon`;
    /// `None` when the store does not name it.
    pub(crate) async fn hold_peer(&self, daemon: &str, payload: Value) -> Option<SubscriptionHold> {
        let (peers, _rejected) = read_peer_store(self.peers_dir.clone()).await;
        let peer = peers.iter().find(|peer| peer.daemon_id == daemon)?;
        Some(self.subscriptions.hold(peer, SharedKind::Machine, payload))
    }

    /// The peers one reader reads. The store is read at the first wait, then
    /// every 30 s.
    pub(crate) fn watch(&self) -> FleetWatch {
        FleetWatch {
            peers_dir: self.peers_dir.clone(),
            subscriptions: Arc::clone(&self.subscriptions),
            held: Vec::new(),
            reread: tokio::time::interval(REREAD_EVERY),
        }
    }
}

/// One held peer: what the store names and what the subscription reads.
struct Held {
    daemon: String,
    state: watch::Receiver<Option<PeerState>>,
    _hold: SubscriptionHold,
}

/// One reader's hold on every peer of the store, in the store's order.
pub(crate) struct FleetWatch {
    peers_dir: PathBuf,
    subscriptions: Arc<PeerSubscriptions>,
    held: Vec<Held>,
    reread: Interval,
}

impl FleetWatch {
    /// The entry of each peer that has a state, marked as read.
    fn entries(&mut self) -> impl Iterator<Item = Entry> + '_ {
        self.held
            .iter_mut()
            .filter_map(|held| peer_entry(&held.daemon, held.state.borrow_and_update().as_ref()))
    }

    /// Wait until a peer's state changes (false) or the store is due to be
    /// read again (true). Safe to drop before it ends.
    async fn wake(&mut self) -> bool {
        tokio::select! {
            () = any_changed(&mut self.held) => false,
            _ = self.reread.tick() => true,
        }
    }

    /// Hold each peer the store names now; a peer gone from the store is let go.
    async fn hold_store(&mut self) {
        let (peers, _rejected) = read_peer_store(self.peers_dir.clone()).await;
        let held = peers.iter().map(|peer| self.hold(peer)).collect();
        // The new holds are taken before the old ones drop, so a peer that
        // stays keeps its upstream channel.
        self.held = held;
    }

    fn hold(&self, peer: &PeerDescriptor) -> Held {
        let hold = self
            .subscriptions
            .hold(peer, SharedKind::Machine, own_meter());
        Held {
            daemon: peer.daemon_id.clone(),
            state: hold.state(),
            _hold: hold,
        }
    }
}

type Changed<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// Wait until any of `held` changes state; with none held, wait forever.
async fn any_changed(held: &mut [Held]) {
    let waits: Vec<Changed<'_>> = held
        .iter_mut()
        .map(|held| {
            let wait: Changed<'_> = Box::pin(state_changed(&mut held.state));
            wait
        })
        .collect();
    if waits.is_empty() {
        std::future::pending::<()>().await;
    }
    futures_util::future::select_all(waits).await;
}

/// Wait for the next state. A subscription lives while it is held, so its
/// end never comes; if it did, this waits forever rather than spin.
async fn state_changed(state: &mut watch::Receiver<Option<PeerState>>) {
    if state.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// The entry of the peer `daemon` in `state`; `None` until its first state.
pub(crate) fn peer_entry(daemon: &str, state: Option<&PeerState>) -> Option<Entry> {
    let entry = match state? {
        PeerState::Live(meter) | PeerState::MeterOnly(meter) => live_entry(daemon, meter)
            .unwrap_or_else(|| Entry::without_numbers(daemon, State::Unsupported)),
        PeerState::Disconnected => Entry::without_numbers(daemon, State::Disconnected),
        PeerState::Unsupported => Entry::without_numbers(daemon, State::Unsupported),
    };
    Some(entry)
}

/// The peer's own entry in its `machine.meter` frame, named by its daemon id.
/// A frame this daemon cannot read gives `None`.
fn live_entry(daemon: &str, meter: &Command) -> Option<Entry> {
    if meter.verb != "machine.meter" {
        return None;
    }
    let own = meter
        .payload
        .get("daemons")?
        .as_array()?
        .iter()
        .find(|entry| entry.get("daemon").and_then(Value::as_str) == Some(LOCAL))?;
    match serde_json::from_value::<Entry>(own.clone()) {
        Ok(entry) => Some(Entry {
            daemon: daemon.to_owned(),
            state: State::Live,
            ..entry
        }),
        Err(error) => {
            tracing::debug!(%error, %daemon, "a peer's meter entry did not parse");
            None
        }
    }
}

/// What a page's `meter` channel reads: this machine's entry, then, unless
/// the open asked for its own machine only, the entry of each peer.
pub(crate) struct MeterFeed {
    pub(super) local: watch::Receiver<Option<Entry>>,
    pub(super) peers: Option<FleetWatch>,
}

impl MeterFeed {
    /// Every entry known now, the local one first, marked as read.
    pub(crate) fn entries(&mut self) -> Vec<Entry> {
        let local = self.local.borrow_and_update().clone();
        let mut entries: Vec<Entry> = local.into_iter().collect();
        if let Some(peers) = &mut self.peers {
            entries.extend(peers.entries());
        }
        entries
    }

    /// Wait until an entry may have changed. False once the machine is gone.
    pub(crate) async fn changed(&mut self) -> bool {
        let Some(peers) = &mut self.peers else {
            return self.local.changed().await.is_ok();
        };
        let reread = tokio::select! {
            changed = self.local.changed() => return changed.is_ok(),
            reread = peers.wake() => reread,
        };
        if reread {
            peers.hold_store().await;
        }
        true
    }
}
