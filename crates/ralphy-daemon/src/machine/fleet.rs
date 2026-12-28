//! The meter of the local fleet (ADR-0107 D1, D10, D11): while a page reads
//! the meter, each peer of the store is held on the shared peer subscription,
//! and the peers' entries join the local one.

use serde_json::Value;
use tokio::sync::watch;

use super::wire::{Entry, State, LOCAL};
use crate::peer::subscription::{PeerState, PeersWatch};
use crate::protocol::Command;

/// The open a main daemon sends: the peer's own machine only, so two daemons
/// that are peers of each other never loop.
pub(super) fn own_meter() -> Value {
    serde_json::json!({ "level": "meter", "own": true })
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
    pub(super) peers: Option<PeersWatch>,
}

impl MeterFeed {
    /// Every entry known now, the local one first, marked as read.
    pub(crate) fn entries(&mut self) -> Vec<Entry> {
        let local = self.local.borrow_and_update().clone();
        let mut entries: Vec<Entry> = local.into_iter().collect();
        if let Some(peers) = &mut self.peers {
            entries.extend(peers.read(peer_entry).into_iter().flatten());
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
