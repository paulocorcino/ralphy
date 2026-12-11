//! The live file-tree watcher (ADR-0036 §4, issue #196): the daemon-side half of
//! the workbench's live tree. A [`WatcherManager`] owns one debounced OS watcher
//! per repo, watching only the directories a browser has actually expanded (a
//! refcounted, lazy watch-set bounded by the screen, not the repo). Each settled
//! event storm is mapped to the watched directory it touched and broadcast as one
//! `tree.dirty` nudge; a tree channel of the page socket
//! (`routes::ws_tree::TreeConn`) turns a nudge into a client push, and the
//! browser re-reads the changed subtree via the existing Observe
//! [`crate::tree::list`] path.
//!
//! Concurrency bridge (mirrors `session.rs`): the notify/debouncer thread forwards
//! raw `Vec<DebouncedEvent>` batches over an `mpsc::unbounded_channel`; a tokio
//! PUMP task maps each event path's parent to a watched rel dir, drops
//! `crate::tree::HARD_EXCLUDE` noise, dedups per batch, and
//! `broadcast::send`s one nudge per distinct dir. The async stack stays confined
//! to this crate.
//!
//! When the watched-dir count crosses `max_watches`, a repo's debouncer is rebuilt
//! on a [`notify::PollWatcher`] (degrade, never fail); the broadcast `Sender` is
//! preserved across the rebuild, so existing subscribers keep receiving. A repo on
//! a disk that sends no change events ([`FsClass::SendsNone`]) polls from its
//! first watch.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

mod events;
mod fs_class;
mod rel;
mod repo_watcher;
pub use fs_class::{fs_class, FsClass};
pub use rel::{is_head_rel, norm_rel};

use repo_watcher::RepoWatcher;

use anyhow::{Context, Result};
use notify::RecursiveMode;
use tokio::sync::broadcast;

/// Default cap on the total watched-dir count before a repo degrades to polling.
/// Bounded by the screen (the expanded set), so the native path comfortably fits.
pub const MAX_WATCHES: usize = 512;

/// The run-snapshot directory (ADR-0047 §9), named by the `runs.watch` /
/// `runs.unwatch` subscription. It once needed an exemption from the pump's
/// gitignore filter (`.ralphy/` is gitignored in every repo ralphy touches);
/// that filter is gone (ADR-0036, amendment 2026-07-26) and this is now an
/// ordinary watch target.
pub const RUNSTATE_REL: &str = ".ralphy/runstate";

/// After this quiet gap the debouncer emits a settled batch, so a storm is few nudges.
const DEBOUNCE_TIMEOUT: Duration = Duration::from_millis(300);

/// Poll cadence once a repo degrades to [`notify::PollWatcher`].
const POLL_INTERVAL: Duration = Duration::from_millis(500);

/// Poll cadence of a repo on a disk that sends no change events. Slower than
/// `POLL_INTERVAL`: a poll stats every watched entry on a disk that is
/// already slow.
pub const SLOW_DISK_POLL: Duration = Duration::from_secs(2);

/// A `tree.dirty` receiver: `(repo slug, rel dir)` — the dir whose one-level
/// listing may have changed and should be re-fetched.
pub type DirtyRx = broadcast::Receiver<(String, String)>;

/// Whether a repo's watcher is the native OS backend or the polling fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchMode {
    Native,
    Poll,
}

/// Shared, refcounted registry of live per-repo watchers. Cheap to clone via
/// `Arc` at the router; every tree connection watches/unwatches through it.
pub struct WatcherManager {
    repos: Mutex<BTreeMap<String, RepoWatcher>>,
    max_watches: usize,
    debounce: Duration,
    /// Reads the class of a new repo's disk; a test swaps it.
    classify: fn(&Path) -> FsClass,
    // notify's `PollWatcher::watch` never returns an error (notify 8.2
    // `poll.rs`), so a test makes the next degrade fail by hand.
    #[cfg(test)]
    fail_next_degrade: std::sync::atomic::AtomicBool,
}

impl std::fmt::Debug for WatcherManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatcherManager")
            .field("max_watches", &self.max_watches)
            .finish_non_exhaustive()
    }
}

impl WatcherManager {
    pub fn new(max_watches: usize) -> Self {
        Self::with_debounce(max_watches, DEBOUNCE_TIMEOUT)
    }

    /// A manager whose watchers settle after `debounce`; `new` passes the production gap.
    pub(crate) fn with_debounce(max_watches: usize, debounce: Duration) -> Self {
        Self {
            repos: Mutex::new(BTreeMap::new()),
            max_watches: max_watches.max(1),
            debounce,
            classify: fs_class,
            #[cfg(test)]
            fail_next_degrade: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Subscribe to `repo`'s `tree.dirty` nudges and watch `rel` (`""` → the repo
    /// root). Creates the repo watcher on first use and the underlying OS watch on
    /// the rel dir's first subscriber; a repeat `watch` of the same dir just bumps
    /// its refcount. Crossing `max_watches` (total watched dirs) degrades this
    /// repo to polling. `root` need not be canonical — it is canonicalized here so
    /// event paths (which notify reports canonicalized) compare cleanly.
    pub fn watch(&self, repo: &str, root: &Path, rel: &str) -> Result<DirtyRx> {
        let rel = norm_rel(rel);
        // `root.join(rel)` must stay inside the root, or the OS watch reports
        // changes outside it (ADR-0036 §5). A `..` is refused by its text first, so
        // a missing path that climbs out is not read as a plain miss; then the path
        // is resolved, so a folder that links out of the root is refused too.
        if rel.split('/').any(|c| c == "..") {
            anyhow::bail!("watch path escapes the repo root: {rel}");
        }
        crate::confine::confine(root, &rel)
            .with_context(|| format!("watch path is not inside the repo root: {rel}"))?;
        let canon_root = std::fs::canonicalize(root)
            .with_context(|| format!("canonicalizing watch root {}", root.display()))?;
        // The disk class is read before the lock: a `statfs` on a hung network
        // mount must not block the other repos.
        let known = lock(&self.repos).contains_key(repo);
        let class = (!known).then(|| (self.classify)(&canon_root));
        let mut repos = lock(&self.repos);
        if !repos.contains_key(repo) {
            let Some(class) = class else {
                // The repo was dropped between the two locks: start over.
                drop(repos);
                return self.watch(repo, root, &rel);
            };
            repos.insert(
                repo.to_owned(),
                RepoWatcher::new(repo, canon_root, self.debounce, class)?,
            );
        }
        // Every failure below leaves the registry as it was: no raised count,
        // and no empty repo watcher.
        let rx = hold(&mut repos, repo, &rel)?;
        self.degrade_past_cap(&mut repos, repo, &rel)?;
        Ok(rx)
    }

    /// Past `max_watches` watched dirs in total, move `repo` to polling. A
    /// failed move releases the hold `watch` just took on `rel`.
    fn degrade_past_cap(
        &self,
        repos: &mut BTreeMap<String, RepoWatcher>,
        repo: &str,
        rel: &str,
    ) -> Result<()> {
        let total: usize = repos.values().map(|r| r.watches.len()).sum();
        if total <= self.max_watches {
            return Ok(());
        }
        #[cfg(test)]
        let degraded = if self
            .fail_next_degrade
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            Err(anyhow::anyhow!("an injected degrade failure"))
        } else {
            repos.get_mut(repo).expect("present").degrade_to_poll()
        };
        #[cfg(not(test))]
        let degraded = repos.get_mut(repo).expect("present").degrade_to_poll();
        if let Err(e) = degraded {
            release(repos, repo, rel);
            return Err(e).context("degrading to polling");
        }
        Ok(())
    }

    /// Release one subscriber's hold on `repo`'s `rel` dir. On the last release the
    /// underlying OS watch is dropped; when a repo has no watched dirs left its
    /// whole watcher (debouncer + pump) tears down. Unknown repo/dir is a no-op.
    pub fn unwatch(&self, repo: &str, rel: &str) {
        let rel = norm_rel(rel);
        release(&mut lock(&self.repos), repo, &rel);
    }

    #[cfg(test)]
    pub(crate) fn watch_refcount(&self, repo: &str, rel: &str) -> u32 {
        let rel = norm_rel(rel);
        lock(&self.repos)
            .get(repo)
            .and_then(|r| r.watches.get(&rel).copied())
            .unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn repo_active(&self, repo: &str) -> bool {
        lock(&self.repos).contains_key(repo)
    }

    #[cfg(test)]
    fn mode(&self, repo: &str) -> Option<WatchMode> {
        lock(&self.repos).get(repo).map(|r| r.mode)
    }
}

/// Take one hold on `repo`'s normalized `rel` dir, under the caller's lock,
/// and subscribe to the repo's nudges. The first hold on a dir adds its OS
/// watch; when that fails, a repo watcher left with no dir goes.
fn hold(repos: &mut BTreeMap<String, RepoWatcher>, repo: &str, rel: &str) -> Result<DirtyRx> {
    let rw = repos.get_mut(repo).expect("just inserted");
    if rw.watches.get(rel).copied().unwrap_or(0) == 0 {
        let target = rw.target(rel);
        if let Err(e) = rw.debouncer.watch(&target, RecursiveMode::NonRecursive) {
            if rw.watches.is_empty() {
                repos.remove(repo);
            }
            return Err(e).with_context(|| format!("watching {}", target.display()));
        }
        lock(&rw.watch_set).insert(rel.to_owned());
    }
    *rw.watches.entry(rel.to_owned()).or_insert(0) += 1;
    Ok(rw.tx.subscribe())
}

/// Lock `mutex` even after a thread panicked while it held it. Each change under
/// these locks is one map or set call, so the data stays whole, and refusing
/// every later lock would stop the tree nudges of every repo.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Drop one hold on `repo`'s normalized `rel` dir, under the caller's lock (see
/// [`WatcherManager::unwatch`]).
fn release(repos: &mut BTreeMap<String, RepoWatcher>, repo: &str, rel: &str) {
    let Some(rw) = repos.get_mut(repo) else {
        return;
    };
    let Some(count) = rw.watches.get_mut(rel) else {
        return;
    };
    *count -= 1;
    if *count == 0 {
        rw.watches.remove(rel);
        lock(&rw.watch_set).remove(rel);
        let target = rw.target(rel);
        // A dir deleted while watched has already lost its OS watch, so this
        // failure is common and changes nothing: it is logged, not returned.
        if let Err(e) = rw.debouncer.unwatch(&target) {
            tracing::debug!(
                repo = %repo, dir = %rel, error = %e,
                "unwatch of a released dir failed"
            );
        }
    }
    if rw.watches.is_empty() {
        repos.remove(repo);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[cfg(target_os = "linux")]
mod wsl_tests;
