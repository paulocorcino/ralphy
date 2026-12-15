//! A send the operator asks for now: the vault modal of a peer checkout sends through the
//! main daemon that holds the peer's claim, with no wait (ADR-0103 amendment 2026-12-15).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::{Sends, VaultKey};

/// How long a send asked for now may take before the operator gets the state as it is.
const NOW_WAIT: Duration = Duration::from_mins(2);

/// One send asked for now, and where its end is told: true when a version was sent.
pub(super) struct NowAsk {
    pub(super) key: VaultKey,
    pub(super) done: oneshot::Sender<bool>,
}

/// Where a send asked for now reaches the running sender of this daemon. Empty while no
/// sender runs: this daemon has no storage provider or no identity.
#[derive(Clone, Default)]
pub(crate) struct SendNow(Arc<OnceLock<UnboundedSender<NowAsk>>>);

impl SendNow {
    /// Links this handle to the sender that reads `line`.
    pub(super) fn attach(&self, line: UnboundedSender<NowAsk>) {
        if self.0.set(line).is_err() {
            tracing::debug!("a second cloud sender was not linked to the send-now handle");
        }
    }

    /// Sends the vault of the checkout `checkout` (`None` for the project's own folder) of the
    /// repo `repo` of the peer `peer` now, and waits for the end. False when this daemon does
    /// not send for that peer, or nothing was sent.
    pub(crate) async fn send(&self, peer: &str, repo: &str, checkout: Option<&str>) -> bool {
        let Some(line) = self.0.get() else {
            return false;
        };
        let key = VaultKey {
            peer: peer.to_owned(),
            repo: repo.to_owned(),
            checkout: checkout.map(str::to_owned),
        };
        let (done, answer) = oneshot::channel();
        if line.send(NowAsk { key, done }).is_err() {
            return false;
        }
        match tokio::time::timeout(NOW_WAIT, answer).await {
            Ok(Ok(sent)) => sent,
            Ok(Err(_)) => false,
            Err(_) => {
                tracing::warn!(peer, repo, "a cloud send asked for now did not end in time");
                false
            }
        }
    }
}

impl Sends {
    /// Send the vault of `ask` now when this daemon sends for its peer: the claim holds, the
    /// peer's switch is on, and it has no connection of its own. Else tell `false` at once.
    pub(super) async fn now(&mut self, ask: NowAsk) {
        let NowAsk { key, done } = ask;
        self.read(&key.peer).await;
        let served = self
            .peers
            .get(&key.peer)
            .is_some_and(|peer| peer.stamps.contains_key(&key));
        if !served {
            tell(done, false);
            return;
        }
        if let Some(timer) = self.timers.remove(&key) {
            timer.abort();
        }
        self.waiters.entry(key.clone()).or_default().push(done);
        if !self.sending.contains_key(&key) {
            self.send(key);
        }
    }

    /// Tell each operator who waits for the send of `key` how it ended.
    pub(super) fn answer_waiters(&mut self, key: &VaultKey, sent: bool) {
        for done in self.waiters.remove(key).unwrap_or_default() {
            tell(done, sent);
        }
    }
}

fn tell(done: oneshot::Sender<bool>, sent: bool) {
    if done.send(sent).is_err() {
        tracing::debug!("the operator stopped waiting for a cloud send");
    }
}
