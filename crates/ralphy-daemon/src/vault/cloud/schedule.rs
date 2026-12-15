//! The send after each change (ADR-0103 D10): one timer per vault id, restarted by each
//! captured version, that sends the vault once the vault space has been quiet for the delay.
//! The switch and the exclusion are read when the timer fires, not when it starts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::Context;
use ralphy_cloud_storage::CloudStorage;

use super::super::capture::lock;

/// How long a vault stays unchanged before its new version is sent.
pub(crate) const SEND_DELAY: Duration = Duration::from_secs(60);

/// The timers of the vaults of one daemon store.
pub(in crate::vault) struct Scheduler {
    storage: Arc<dyn CloudStorage>,
    store: PathBuf,
    host: String,
    delay: Duration,
    runtime: tokio::runtime::Handle,
    timers: Mutex<BTreeMap<String, tokio::task::JoinHandle<()>>>,
    /// Held for the whole of a send: two sends never run at once.
    sending: Mutex<()>,
}

static RUNNING: OnceLock<Arc<Scheduler>> = OnceLock::new();

/// Starts the sends after each change of the vaults of the daemon store `store`.
pub(crate) fn start(storage: Arc<dyn CloudStorage>, store: &Path, host: String) {
    match Scheduler::new(storage, store, host, SEND_DELAY) {
        Ok(scheduler) => {
            if RUNNING.set(scheduler).is_err() {
                tracing::warn!("the cloud sends were already started");
            }
        }
        Err(e) => tracing::warn!(error = format!("{e:#}"), "the cloud sends did not start"),
    }
}

/// The vault of `checkout` has a new version: the scheduler the daemon started waits again.
pub(in crate::vault) fn changed(checkout: &Path) {
    if let Some(scheduler) = RUNNING.get() {
        scheduler.changed(checkout);
    }
}

/// The scheduler the daemon started: none on a daemon with no storage provider.
pub(in crate::vault) fn running() -> Option<&'static Arc<Scheduler>> {
    RUNNING.get()
}

impl Scheduler {
    /// A scheduler that sends `delay` after the last change; called inside the daemon's runtime.
    pub(in crate::vault) fn new(
        storage: Arc<dyn CloudStorage>,
        store: &Path,
        host: String,
        delay: Duration,
    ) -> anyhow::Result<Arc<Scheduler>> {
        let runtime = tokio::runtime::Handle::try_current()
            .context("the cloud sends run inside the daemon's runtime")?;
        Ok(Arc::new(Scheduler {
            storage,
            store: store.to_path_buf(),
            host,
            delay,
            runtime,
            timers: Mutex::new(BTreeMap::new()),
            sending: Mutex::new(()),
        }))
    }

    /// Starts the timer of the vault of `checkout` again.
    pub(in crate::vault) fn changed(self: &Arc<Self>, checkout: &Path) {
        let key = timer_key(checkout);
        let mut timers = lock(&self.timers);
        if let Some(old) = timers.remove(&key) {
            old.abort();
        }
        timers.insert(key, self.timer(checkout));
    }

    /// Starts the timer of the vault of `checkout`, whose change waits for a send, unless one
    /// runs: a running timer is not restarted.
    pub(in crate::vault) fn send_waiting(self: &Arc<Self>, checkout: &Path) {
        let key = timer_key(checkout);
        let mut timers = lock(&self.timers);
        if timers.get(&key).is_some_and(|task| !task.is_finished()) {
            return;
        }
        timers.insert(key, self.timer(checkout));
    }

    /// Whether this scheduler's daemon sends its vaults by itself.
    pub(in crate::vault) fn sends_by_itself(&self) -> bool {
        super::sends_by_itself(self.storage.as_ref())
    }

    /// A task that sends the vault of `checkout` after the delay.
    fn timer(self: &Arc<Self>, checkout: &Path) -> tokio::task::JoinHandle<()> {
        let me = Arc::clone(self);
        let checkout = checkout.to_path_buf();
        let delay = self.delay;
        self.runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            let sent = tokio::task::spawn_blocking(move || me.send(&checkout)).await;
            if let Err(e) = sent {
                tracing::warn!(error = %e, "a cloud send stopped");
            }
        })
    }

    fn send(&self, checkout: &Path) {
        self.fire(checkout, jiff::Timestamp::now());
    }

    /// The timer of the vault of `checkout` ended at `now`: send it when the vault space is on
    /// and the vault is not excluded. With no connection of its own, this daemon sends nothing
    /// and keeps the change as waiting for its main daemon.
    pub(in crate::vault) fn fire(&self, checkout: &Path, now: jiff::Timestamp) {
        let _one = lock(&self.sending);
        if !self.sends_by_itself() {
            if let Err(e) = super::pending::keep(checkout, &self.store, now) {
                tracing::warn!(
                    error = format!("{e:#}"),
                    "a waiting vault change was not kept"
                );
            }
            return;
        }
        let sent = super::send_if_allowed(
            self.storage.as_ref(),
            checkout,
            &self.store,
            &self.host,
            now,
        );
        if let Err(e) = sent {
            tracing::warn!(error = ?e, "the cloud send of a vault did not run");
        }
    }
}

/// The vault id of the vault of `checkout`, or its folder for a vault that has none yet.
fn timer_key(checkout: &Path) -> String {
    match super::file_vault_id(checkout) {
        Some(id) => id.to_string(),
        None => checkout.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
mod tests;
