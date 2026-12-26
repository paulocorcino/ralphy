//! Capture (ADR-0092 D9): the daemon keeps a new version of a vault entry when the content hash
//! of its file changes. Each open vault is followed: its entries are compared with the disk at
//! once, at open and at daemon start, and the folders that hold them are watched. A nudge waits
//! for a quiet time before the files are read, so an editor that saves many times gives one
//! version. No log line carries content (D14): a line names a path and a size.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::Context;

use super::body::{Anchor, Body};
use super::entries::{self, Captured, EntryError, Snapshot, ENTRY_LIMIT};
use super::keystore::KeyStore;
use super::outside;
use crate::confine::{confine, ConfineError};
use crate::registry;
use crate::watch::{self, WatcherManager};

mod full;
mod nudges;
mod vault_file;
use full::note_full;
pub(crate) use full::{add_dropped, dropped, forget, full_vaults, FullVault};
pub(super) use nudges::nudged;
pub(crate) use vault_file::{change, read_checked, read_open, BodyError};
pub(super) use vault_file::{
    keep_root, put_back, replace_identity, rewrite, write_first, write_over, write_whole,
};
#[cfg(test)]
pub(super) use vault_file::{replace, replace_identity_proved, write_or_undo};

/// The quiet time after the last change of a folder before its files are read. The watcher's
/// own 300 ms come first.
const QUIET: Duration = Duration::from_secs(1);

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A file as the capture reads it.
pub(crate) struct FileNow {
    pub(crate) content: Vec<u8>,
    pub(crate) executable: bool,
}

impl FileNow {
    pub(crate) fn snapshot<'a>(&'a self, time: &'a str) -> Snapshot<'a> {
        Snapshot {
            content: &self.content,
            executable: self.executable,
            time,
        }
    }
}

/// Why the file of an entry was not read.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    /// `..`, an absolute path, or a link that points out of the checkout.
    #[error("the path leads outside the checkout")]
    Escape,
    #[error("no file is at the path")]
    Missing,
    #[error("the path is not a file")]
    NotAFile,
    #[error(transparent)]
    Io(std::io::Error),
}

impl From<std::io::Error> for ReadError {
    fn from(e: std::io::Error) -> ReadError {
        if e.kind() == std::io::ErrorKind::NotFound {
            ReadError::Missing
        } else {
            ReadError::Io(e)
        }
    }
}

/// The file of the entry `path` of `checkout`, read only when it resolves inside the checkout.
pub(crate) fn read_entry(checkout: &Path, path: &str) -> Result<FileNow, ReadError> {
    let file = confine(checkout, path).map_err(|e| match e {
        ConfineError::Escape => ReadError::Escape,
        ConfineError::NotFound => ReadError::Missing,
    })?;
    read_file(&file)
}

/// The file at `file`, a path a rule of the vault accepted.
pub(super) fn read_file(file: &Path) -> Result<FileNow, ReadError> {
    if !std::fs::metadata(file)?.is_file() {
        return Err(ReadError::NotAFile);
    }
    let opened = std::fs::File::open(file)?;
    let meta = opened.metadata()?;
    Ok(FileNow {
        content: read_capped(opened, meta.len())?,
        executable: is_executable(&meta),
    })
}

/// At most [`ENTRY_LIMIT`] + 1 bytes of `reader`, whose size is `len`: enough to see that a
/// file is too large, without reading all of it.
pub(super) fn read_capped(reader: impl Read, len: u64) -> std::io::Result<Vec<u8>> {
    let cap = ENTRY_LIMIT + 1;
    let mut content = Vec::with_capacity(usize::try_from(len.min(cap)).unwrap_or_default());
    reader.take(cap).read_to_end(&mut content)?;
    Ok(content)
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &std::fs::Metadata) -> bool {
    false
}

/// Now, in RFC 3339.
pub(crate) fn now() -> String {
    jiff::Timestamp::now().to_string()
}

/// The canonical checkout, the key of what this module keeps about a vault.
fn key_of(checkout: &Path) -> PathBuf {
    std::fs::canonicalize(checkout).unwrap_or_else(|_| checkout.to_path_buf())
}

/// What a capture did with one entry.
pub(super) enum Outcome {
    Kept(Captured, usize),
    Refused(EntryError),
    Missing,
    NotRead(ReadError),
}

pub(super) fn capture_one(body: &mut Body, checkout: &Path, path: &str, time: &str) -> Outcome {
    capture_read(body, path, read_entry(checkout, path), time)
}

/// Captures `read`, the file of the entry `path` as it was just read.
pub(super) fn capture_read(
    body: &mut Body,
    path: &str,
    read: Result<FileNow, ReadError>,
    time: &str,
) -> Outcome {
    match read {
        Ok(file) => match entries::capture(body, path, file.snapshot(time)) {
            Ok(captured) => Outcome::Kept(captured, file.content.len()),
            Err(e) => Outcome::Refused(e),
        },
        Err(ReadError::Missing) => {
            entries::mark_missing(body, path);
            Outcome::Missing
        }
        Err(e) => Outcome::NotRead(e),
    }
}

/// The folder of an entry path, as the watcher names it: `""` for the checkout root.
fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The paths of the entries of the checkout in `dir`, or in every folder.
pub(super) fn paths_in(body: &Body, dir: Option<&str>) -> Vec<String> {
    let in_checkout = body.entries.iter().filter(|e| e.anchor == Anchor::Checkout);
    in_checkout
        .filter(|e| dir.is_none_or(|dir| dir_of(&e.path) == dir))
        .map(|e| e.path.clone())
        .collect()
}

/// The folders that hold the entries of the checkout.
fn dirs_of(body: &Body) -> BTreeSet<String> {
    let paths = paths_in(body, None);
    paths.iter().map(|p| dir_of(p).to_owned()).collect()
}

fn report(key: &Path, repo: Option<&str>, path: &str, outcome: Outcome) {
    match outcome {
        Outcome::Kept(Captured::Recorded { dropped }, size) => {
            tracing::info!(path, size, "the vault kept a new version of a file");
            add_dropped(key, dropped);
            note_full(key, repo, path, false);
        }
        Outcome::Kept(Captured::Unchanged, _) => note_full(key, repo, path, false),
        Outcome::Refused(e) => {
            tracing::warn!(path, error = %e, "the vault did not keep a file");
            note_full(key, repo, path, e == EntryError::VaultFull);
        }
        Outcome::Missing => tracing::debug!(path, "a file of the vault is not on the disk"),
        Outcome::NotRead(ReadError::Escape) => {
            tracing::warn!(
                path,
                "a vault entry leads outside the checkout; it is not read"
            );
        }
        Outcome::NotRead(e) => {
            tracing::warn!(path, error = %e, "could not read a file of the vault");
        }
    }
}

/// Logs what a capture did with each entry; the body after it, unless the vault is gone,
/// closed, or changed outside the daemon: then nothing is written (ADR-0092 D2c).
pub(super) fn reported(
    key: &Path,
    repo: Option<&str>,
    changed: Result<(Body, Vec<(String, Outcome)>), BodyError>,
) -> Option<Body> {
    match changed {
        Ok((body, outcomes)) => {
            for (path, outcome) in outcomes {
                report(key, repo, &path, outcome);
            }
            Some(body)
        }
        Err(BodyError::Missing | BodyError::Closed | BodyError::Changed | BodyError::Gone) => None,
        Err(e) => {
            tracing::warn!(error = ?e, "the vault capture could not read the vault");
            None
        }
    }
}

/// Captures the entries of the checkout in the folder of a nudge.
fn scan_nudged(capture: &Arc<Capture>, key: &Path, repo: Option<&str>, dir: Option<&str>) {
    capture.scan(key, repo, dir);
}

/// The capture of the open vaults of one daemon store.
pub(crate) struct Capture {
    pub(super) keys: KeyStore,
    registry_path: PathBuf,
    pub(super) watchers: WatcherManager,
    quiet: Duration,
    pub(super) runtime: tokio::runtime::Handle,
    followed: Mutex<BTreeMap<PathBuf, Followed>>,
    pub(super) outside: outside::Watches,
}

/// The watched folders of one followed checkout, and the task that reads their nudges.
#[derive(Default)]
struct Followed {
    dirs: BTreeSet<String>,
    task: Option<tokio::task::JoinHandle<()>>,
}

static RUNNING: OnceLock<Arc<Capture>> = OnceLock::new();

/// Starts the capture of every open vault of the daemon whose registry is `registry_path`.
pub(crate) fn start(registry_path: &Path) {
    let Some(store) = registry_path.parent() else {
        return;
    };
    let watchers = WatcherManager::new(watch::MAX_WATCHES);
    let capture = match Capture::new(store, registry_path, watchers, QUIET) {
        Ok(capture) => capture,
        Err(e) => {
            tracing::warn!(error = format!("{e:#}"), "the vault capture did not start");
            return;
        }
    };
    if RUNNING.set(Arc::clone(&capture)).is_ok() {
        let runtime = capture.runtime.clone();
        drop(runtime.spawn_blocking(move || capture.catch_up()));
    }
}

/// Follows `checkout` with the capture the daemon started, if any.
pub(crate) fn follow_running(checkout: &Path) {
    if let Some(capture) = RUNNING.get() {
        capture.follow(checkout);
    }
}

impl Capture {
    /// A capture with the key store of `store_dir`; called inside the daemon's runtime.
    pub(crate) fn new(
        store_dir: &Path,
        registry_path: &Path,
        watchers: WatcherManager,
        quiet: Duration,
    ) -> anyhow::Result<Arc<Capture>> {
        let runtime = tokio::runtime::Handle::try_current()
            .context("the vault capture runs inside the daemon's runtime")?;
        Ok(Arc::new(Capture {
            keys: KeyStore::in_store(store_dir),
            registry_path: registry_path.to_path_buf(),
            watchers,
            quiet,
            runtime,
            followed: Mutex::new(BTreeMap::new()),
            outside: Mutex::new(BTreeMap::new()),
        }))
    }

    /// Follows every vault the key store keeps open.
    pub(crate) fn catch_up(self: &Arc<Self>) {
        match self.keys.checkouts() {
            Ok(checkouts) => checkouts.iter().for_each(|checkout| self.follow(checkout)),
            Err(e) => tracing::warn!(
                error = format!("{e:#}"),
                "the vault key store is unreadable"
            ),
        }
    }

    /// Captures every entry of the vault of `checkout` now, then watches the folders of its
    /// entries, outside the checkout too. A vault that is gone or closed is no longer watched.
    pub(crate) fn follow(self: &Arc<Self>, checkout: &Path) {
        let key = key_of(checkout);
        let repo = self.repo_of(&key);
        let dirs = self.scan(&key, repo.as_deref(), None);
        self.watch(&key, repo.as_deref(), dirs.unwrap_or_default());
        self.follow_outside(&key, repo.as_deref());
    }

    /// Captures the entries in `dir`, or every entry; returns the folders of the entries.
    fn scan(&self, key: &Path, repo: Option<&str>, dir: Option<&str>) -> Option<BTreeSet<String>> {
        let time = now();
        let changed = change(key, &self.keys, |body| {
            let paths = paths_in(body, dir);
            let outcomes: Vec<(String, Outcome)> = paths
                .into_iter()
                .map(|path| {
                    let outcome = capture_one(body, key, &path, &time);
                    (path, outcome)
                })
                .collect();
            outcomes
        });
        reported(key, repo, changed).map(|body| dirs_of(&body))
    }

    /// The registry key of the repo that holds `checkout`: the deepest registered folder.
    fn repo_of(&self, checkout: &Path) -> Option<String> {
        let store = match registry::load_from(&self.registry_path) {
            Ok(store) => store,
            Err(e) => {
                tracing::warn!(
                    error = format!("{e:#}"),
                    "the vault capture could not read the registry"
                );
                return None;
            }
        };
        let roots = store.repos.iter().filter_map(|(slug, e)| match std::fs::canonicalize(&e.path) {
            Ok(root) => Some((slug, root)),
            Err(err) => {
                tracing::debug!(repo = %slug, error = %err, "a registered folder does not resolve");
                None
            }
        });
        roots
            .filter(|(_, root)| checkout.starts_with(root))
            .max_by_key(|(_, root)| root.components().count())
            .map(|(slug, _)| slug.clone())
    }

    /// Watches exactly `dirs` of the checkout `key`, and reads their nudges in one task.
    fn watch(self: &Arc<Self>, key: &Path, repo: Option<&str>, dirs: BTreeSet<String>) {
        let name = key.to_string_lossy().into_owned();
        let mut followed = lock(&self.followed);
        let mut state = followed.remove(key).unwrap_or_default();
        for gone in state.dirs.difference(&dirs) {
            self.watchers.unwatch(&name, gone);
        }
        state.dirs.retain(|dir| dirs.contains(dir));
        let _entered = self.runtime.enter();
        for dir in dirs {
            if !state.dirs.contains(&dir) {
                self.hold(&mut state, (&name, key), &dir, repo);
            }
        }
        if !state.dirs.is_empty() {
            followed.insert(key.to_path_buf(), state);
        } else if let Some(task) = state.task {
            task.abort();
        }
    }

    fn hold(
        self: &Arc<Self>,
        state: &mut Followed,
        (name, key): (&str, &Path),
        dir: &str,
        repo: Option<&str>,
    ) {
        let rx = match self.watchers.watch(name, key, dir) {
            Ok(rx) => rx,
            Err(e) => {
                tracing::debug!(
                    error = format!("{e:#}"),
                    dir,
                    "a folder of the vault is not watched"
                );
                return;
            }
        };
        state.dirs.insert(dir.to_owned());
        if state.task.is_none() {
            let task = nudged(
                Arc::downgrade(self),
                key.to_path_buf(),
                repo.map(str::to_owned),
                rx,
                scan_nudged,
            );
            state.task = Some(self.runtime.spawn(task));
        }
    }
}
