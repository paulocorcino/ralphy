//! The lock of a read-out that may cost a paid call, on disk beside the stored
//! readings (ADR-0098 D12). While the version of the vendor CLI is the one
//! that was locked, the daemon starts no read of that agent, across restarts.
//! The file holds a version, a reason word and a time, and nothing else.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use super::reading::LockReason;
use crate::session::Agent;

/// What a read-out of the version of an agent's CLI gives, `None` when it
/// cannot be read.
#[derive(Clone)]
pub(super) struct VersionSource(Arc<dyn Fn(Agent) -> Option<String> + Send + Sync>);

impl VersionSource {
    pub(super) fn new(read: impl Fn(Agent) -> Option<String> + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    /// The version of the installed CLI of an agent, as `--version` prints it.
    pub(super) fn installed() -> Self {
        Self::new(|agent| {
            let program = agent.locate_program()?;
            ralphy_proc_util::hook_form::read_version(&program, std::time::Duration::from_secs(5))
        })
    }

    pub(super) fn read(&self, agent: Agent) -> Option<String> {
        (self.0)(agent)
    }
}

impl std::fmt::Debug for VersionSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VersionSource")
    }
}

/// A lock: the version that was locked, why, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Lock {
    pub(super) version: Option<String>,
    pub(super) reason: LockReason,
    pub(super) at: String,
}

impl Lock {
    pub(super) fn new(version: Option<String>, reason: LockReason, at: jiff::Timestamp) -> Self {
        Self {
            version,
            reason,
            at: ralphy_time::secs_z(at),
        }
    }

    /// Whether the lock still holds when the CLI's version is `current`. A
    /// version that cannot be read keeps it: a call that is not made costs
    /// nothing. A lock with no version ends when a version is read. A lock
    /// whose reason shows no cost, written before the D12 amendment of
    /// 2026-12-22, ends at once.
    pub(super) fn holds(&self, current: Option<&str>) -> bool {
        if !may_cost(self.reason) {
            return false;
        }
        match (self.version.as_deref(), current) {
            (_, None) => true,
            (None, Some(_)) => false,
            (Some(locked), Some(current)) => locked == current,
        }
    }
}

/// Whether a reply locked for `reason` may have been a paid call (D12).
fn may_cost(reason: LockReason) -> bool {
    match reason {
        LockReason::NotLocal | LockReason::Spent => true,
        LockReason::Unreadable | LockReason::TimedOut => false,
    }
}

/// The lock file of `agent` in the daemon store.
pub(super) fn file(store: &Path, agent: &str) -> PathBuf {
    store.join(format!("quota-{agent}-lock.json"))
}

/// The lock in `path`. A file that is missing gives none; one that cannot be
/// read is logged without its content and gives none.
pub(super) fn load(path: &Path) -> Option<Lock> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => {
            tracing::warn!("a stored quota lock could not be read");
            return None;
        }
    };
    let lock = serde_json::from_slice(&bytes).ok();
    if lock.is_none() {
        tracing::warn!("a stored quota lock is ignored: the file is not a lock");
    }
    lock
}

/// Write `lock` whole to `path`, owner-only.
pub(super) fn save(path: &Path, lock: &Lock) -> anyhow::Result<()> {
    let bytes = serde_json::to_vec(lock).context("serializing the quota lock")?;
    crate::owner_only::write_owner_only(path, &bytes)
}

/// Remove the lock file at `path`; a file that is not there is removed.
pub(super) fn clear(path: &Path) -> anyhow::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).context("removing the quota lock")
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
