//! One repo's watcher and its two backends: the native OS debouncer and the
//! polling fallback, each wired to a tokio pump that turns settled batches into
//! `tree.dirty` nudges.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use notify::{EventKindMask, PollWatcher, RecursiveMode};
use notify_debouncer_full::{
    new_debouncer, new_debouncer_opt, Config, DebounceEventResult, DebouncedEvent, Debouncer,
    RecommendedCache,
};
use tokio::sync::{broadcast, mpsc};

use super::events::changes_no_listing;
use super::{is_head_rel, lock, FsClass, WatchMode, POLL_INTERVAL, SLOW_DISK_POLL};
use crate::tree::HARD_EXCLUDE;

/// Broadcast backlog per repo. A nudge is a tiny `(repo, rel)` pair; a slow
/// subscriber that lags just re-reads once it catches up (idempotent).
const BROADCAST_CAP: usize = 256;

/// The kind of debouncer to build, its quiet gap, and the cadence of a poll one.
#[derive(Clone, Copy)]
struct Backend {
    mode: WatchMode,
    debounce: Duration,
    poll_interval: Duration,
}

impl Backend {
    /// The first backend of a repo: native, or a slow poll on a disk that sends
    /// no change events.
    fn first(class: FsClass, debounce: Duration) -> Self {
        let (mode, poll_interval) = match class {
            FsClass::SendsEvents => (WatchMode::Native, POLL_INTERVAL),
            FsClass::SendsNone => (WatchMode::Poll, SLOW_DISK_POLL),
        };
        Self {
            mode,
            debounce,
            poll_interval,
        }
    }
}

/// Either backend behind one repo's debouncer. `notify::PollWatcher` is a drop-in
/// `Watcher`, so degrade-not-fail is one enum flip; `watch`/`unwatch` dispatch.
pub(super) enum AnyDebouncer {
    Native(Debouncer<notify::RecommendedWatcher, RecommendedCache>),
    Poll(Debouncer<PollWatcher, RecommendedCache>),
}

impl AnyDebouncer {
    pub(super) fn watch(&mut self, path: &Path, mode: RecursiveMode) -> notify::Result<()> {
        match self {
            AnyDebouncer::Native(d) => d.watch(path, mode),
            AnyDebouncer::Poll(d) => d.watch(path, mode),
        }
    }

    pub(super) fn unwatch(&mut self, path: &Path) -> notify::Result<()> {
        match self {
            AnyDebouncer::Native(d) => d.unwatch(path),
            AnyDebouncer::Poll(d) => d.unwatch(path),
        }
    }
}

/// One repo's watcher: its debouncer, canonical root, refcounted watch-set, the
/// nudge broadcaster, and its current mode. `watches` (refcounts) is manager-owned
/// under the outer lock; `watch_set` mirrors its keys for the pump to read without
/// touching the outer lock.
pub(super) struct RepoWatcher {
    repo: String,
    root: PathBuf,
    pub(super) debouncer: AnyDebouncer,
    pub(super) watches: BTreeMap<String, u32>,
    pub(super) watch_set: Arc<Mutex<BTreeSet<String>>>,
    pub(super) tx: broadcast::Sender<(String, String)>,
    pub(super) mode: WatchMode,
    debounce: Duration,
}

impl RepoWatcher {
    pub(super) fn new(
        repo: &str,
        canon_root: PathBuf,
        debounce: Duration,
        class: FsClass,
    ) -> Result<Self> {
        let (tx, _rx0) = broadcast::channel(BROADCAST_CAP);
        let watch_set = Arc::new(Mutex::new(BTreeSet::new()));
        let backend = Backend::first(class, debounce);
        if class == FsClass::SendsNone {
            tracing::info!(repo = %repo, "the disk sends no change events: the repo is polled");
        }
        let debouncer = spawn_backend(
            backend,
            repo.to_owned(),
            canon_root.clone(),
            Arc::clone(&watch_set),
            tx.clone(),
        )?;
        Ok(Self {
            repo: repo.to_owned(),
            root: canon_root,
            debouncer,
            watches: BTreeMap::new(),
            watch_set,
            tx,
            mode: backend.mode,
            debounce,
        })
    }

    /// Absolute path of a watched rel dir (`""` → the root).
    pub(super) fn target(&self, rel: &str) -> PathBuf {
        if rel.is_empty() {
            self.root.clone()
        } else {
            self.root.join(rel)
        }
    }

    /// Rebuild this repo's debouncer on [`notify::PollWatcher`] and re-add every
    /// watched dir. The broadcast `Sender` is REUSED, so existing subscribers keep
    /// receiving; the old debouncer (and its pump) tear down as it drops.
    pub(super) fn degrade_to_poll(&mut self) -> Result<()> {
        if self.mode == WatchMode::Poll {
            return Ok(());
        }
        let mut new_deb = spawn_backend(
            Backend {
                mode: WatchMode::Poll,
                debounce: self.debounce,
                poll_interval: POLL_INTERVAL,
            },
            self.repo.clone(),
            self.root.clone(),
            Arc::clone(&self.watch_set),
            self.tx.clone(),
        )?;
        let dirs: Vec<String> = self.watches.keys().cloned().collect();
        for rel in &dirs {
            let target = self.target(rel);
            new_deb
                .watch(&target, RecursiveMode::NonRecursive)
                .with_context(|| format!("re-watching {} under poll", target.display()))?;
        }
        self.debouncer = new_deb;
        self.mode = WatchMode::Poll;
        Ok(())
    }
}

/// Spawn a debouncer of the given `mode` plus its pump task, wired so settled
/// batches flow debouncer-thread → mpsc → pump → broadcast. Must be called within
/// a tokio runtime (the pump is a `tokio::spawn`).
fn spawn_backend(
    backend: Backend,
    repo: String,
    root: PathBuf,
    watch_set: Arc<Mutex<BTreeSet<String>>>,
    tx: broadcast::Sender<(String, String)>,
) -> Result<AnyDebouncer> {
    let Backend {
        mode,
        debounce,
        poll_interval,
    } = backend;
    let (evt_tx, evt_rx) = mpsc::unbounded_channel::<Vec<DebouncedEvent>>();
    tokio::spawn(pump(repo, root, watch_set, evt_rx, tx));
    // The handler runs on the debouncer's own std thread; forward the batch and let
    // the pump do the tokio-side work. A closed mpsc (pump gone) just drops it.
    let handler = move |res: DebounceEventResult| {
        if let Ok(events) = res {
            // A closed channel means the pump is gone, and the batch has no reader.
            match evt_tx.send(events) {
                Ok(()) | Err(_) => {}
            }
        }
    };
    let deb = match mode {
        WatchMode::Native => AnyDebouncer::Native(
            new_debouncer(debounce, None, handler).context("building the native debouncer")?,
        ),
        WatchMode::Poll => AnyDebouncer::Poll(
            new_debouncer_opt::<_, PollWatcher, RecommendedCache>(
                Config::default().with_timeout(debounce).with_notify_config(
                    notify::Config::default()
                        .with_event_kinds(EventKindMask::CORE)
                        .with_poll_interval(poll_interval),
                ),
                handler,
                RecommendedCache::new(),
            )
            .context("building the poll debouncer")?,
        ),
    };
    Ok(deb)
}

/// The tokio pump: map each settled batch to the distinct watched dirs it touched
/// and broadcast one nudge per dir. Ends when the debouncer (its mpsc sender) is
/// dropped — the natural teardown when a `RepoWatcher` is removed or rebuilt.
async fn pump(
    repo: String,
    root: PathBuf,
    watch_set: Arc<Mutex<BTreeSet<String>>>,
    mut evt_rx: mpsc::UnboundedReceiver<Vec<DebouncedEvent>>,
    tx: broadcast::Sender<(String, String)>,
) {
    while let Some(batch) = evt_rx.recv().await {
        for rel in touched_dirs(&batch, &root, &watch_set) {
            // No subscribers → Err; ignored (a nudge with no listener is a no-op).
            // A broadcast with no subscriber is an error, and a nudge to no one is fine.
            match tx.send((repo.clone(), rel)) {
                Ok(_) | Err(_) => {}
            }
        }
    }
}

/// The distinct watched dirs one settled batch touched, in sorted order.
/// Sync on purpose: the watch-set lock is never held across an `.await`.
fn touched_dirs(
    batch: &[DebouncedEvent],
    root: &Path,
    watch_set: &Mutex<BTreeSet<String>>,
) -> BTreeSet<String> {
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    for event in batch {
        if changes_no_listing(event) {
            continue;
        }
        for path in &event.paths {
            if let Some(rel) = map_to_watched_dir(root, path, watch_set) {
                dirs.insert(rel);
            }
        }
    }
    dirs
}

/// Map one event path to the watched rel dir it belongs to, or `None` to drop it.
/// Drops: paths outside the canonical root, [`HARD_EXCLUDE`] children (a
/// `NonRecursive` root watch still fires a Modify on a child dir like
/// `node_modules`), and any parent dir not in the current watch-set. Gitignored
/// paths nudge like any other (ADR-0036, amendment 2026-07-26) — the tree lists
/// them, so it must also refresh them.
fn map_to_watched_dir(
    root: &Path,
    path: &Path,
    watch_set: &Mutex<BTreeSet<String>>,
) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let child = rel.file_name()?.to_str()?;
    let parent = rel_to_slug(rel.parent()?);
    if HARD_EXCLUDE.contains(&child) {
        return None;
    }
    // A HEAD rel nudges on its `HEAD` child alone. `git status` rewrites the
    // `index` beside it, and the nudge is answered with a `git status`, so any
    // other child would loop.
    if is_head_rel(&parent) && child != "HEAD" {
        return None;
    }
    let set = lock(watch_set);
    set.contains(&parent).then_some(parent)
}

/// A repo-relative path as a `/`-joined slug (the watch-set / wire form), so the
/// comparison never trips on Windows `\` vs the `/` the browser sends. Empty for
/// the root.
fn rel_to_slug(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_with_no_events_is_polled_at_the_slow_gap() {
        let slow = Backend::first(FsClass::SendsNone, Duration::ZERO);
        assert_eq!(slow.mode, WatchMode::Poll);
        assert_eq!(slow.poll_interval, SLOW_DISK_POLL);
        let native = Backend::first(FsClass::SendsEvents, Duration::ZERO);
        assert_eq!(native.mode, WatchMode::Native);
    }
}
