//! The peers of one store on the shared subscriptions: one of them held for a
//! view, or each of them held while a page shows them all.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::watch;
use tokio::time::Interval;

use super::{PeerState, PeerSubscriptions, SharedKind, SubscriptionHold, Timing};
use crate::peer::client::SelfRef;
use crate::peer::{read_peer_store, PeerDescriptor};

/// How often a reader reads the peer store again.
const REREAD_EVERY: Duration = Duration::from_secs(30);

/// The peers of a daemon's store, and the one set of their subscriptions that
/// every feature of the daemon shares.
#[derive(Debug, Clone)]
pub(crate) struct StorePeers {
    peers_dir: PathBuf,
    subscriptions: Arc<PeerSubscriptions>,
}

impl StorePeers {
    /// The peers of `peers_dir`, dialed as `me`.
    pub(crate) fn new(peers_dir: PathBuf, me: SelfRef<'_>) -> Self {
        Self {
            peers_dir,
            subscriptions: PeerSubscriptions::new(me, Timing::PRODUCTION),
        }
    }

    /// Holds `payload` on the shared subscription of the peer `daemon`;
    /// `None` when the store does not name it.
    pub(crate) async fn hold(
        &self,
        daemon: &str,
        kind: SharedKind,
        payload: Value,
    ) -> Option<SubscriptionHold> {
        let (peers, _rejected) = read_peer_store(self.peers_dir.clone()).await;
        let peer = peers.iter().find(|peer| peer.daemon_id == daemon)?;
        Some(self.subscriptions.hold(peer, kind, payload))
    }

    /// Every peer, held with `payload` for one reader. The store is read at the
    /// first wait, then every 30 s.
    pub(crate) fn watch(&self, kind: SharedKind, payload: Value) -> PeersWatch {
        PeersWatch {
            peers: self.clone(),
            kind,
            payload,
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
pub(crate) struct PeersWatch {
    peers: StorePeers,
    kind: SharedKind,
    payload: Value,
    held: Vec<Held>,
    reread: Interval,
}

impl PeersWatch {
    /// Gives `read` the state of each peer, `None` until its first one, and
    /// marks it as read.
    pub(crate) fn read<T>(
        &mut self,
        mut read: impl FnMut(&str, Option<&PeerState>) -> T,
    ) -> Vec<T> {
        let held = self.held.iter_mut();
        held.map(|held| read(&held.daemon, held.state.borrow_and_update().as_ref()))
            .collect()
    }

    /// Wait until a peer's state changes (false) or the store is due to be
    /// read again (true). Safe to drop before it ends.
    pub(crate) async fn wake(&mut self) -> bool {
        tokio::select! {
            () = any_changed(&mut self.held) => false,
            _ = self.reread.tick() => true,
        }
    }

    /// Hold each peer the store names now; a peer gone from the store is let go.
    pub(crate) async fn hold_store(&mut self) {
        let (peers, _rejected) = read_peer_store(self.peers.peers_dir.clone()).await;
        let held = peers.iter().map(|peer| self.hold(peer)).collect();
        // The new holds are taken before the old ones drop, so a peer that
        // stays keeps its upstream channel.
        self.held = held;
    }

    fn hold(&self, peer: &PeerDescriptor) -> Held {
        let subscriptions = &self.peers.subscriptions;
        let hold = subscriptions.hold(peer, self.kind, self.payload.clone());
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
