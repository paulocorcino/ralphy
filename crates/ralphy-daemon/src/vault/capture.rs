//! Capture (ADR-0092 D9): the daemon keeps a new version of a vault entry when the content hash
//! of its file changes. Each open vault is followed: its entries are compared with the disk at
//! once, at open and at daemon start, and the folders that hold them are watched. A nudge waits
//! for a quiet time before the files are read, so an editor that saves many times gives one
//! version. No log line carries content (D14): a line names a path and a size.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use age::pq;
use anyhow::Context;

use super::body::{Anchor, Body};
use super::entries::{self, Captured, EntryError, Snapshot};
use super::format::{self, VaultError};
use super::keystore::{self, KeyStore};
use super::FILE_NAME;
use crate::registry;
use crate::watch::{self, WatcherManager};

mod nudges;
use nudges::nudged;

/// The quiet time after the last change of a folder before its files are read. The watcher's
/// own 300 ms come first.
const QUIET: Duration = Duration::from_secs(1);

/// Why the body of a vault could not be read or written.
#[derive(Debug)]
pub(crate) enum BodyError {
    /// The checkout has no vault file.
    Missing,
    /// The key store keeps no identity for this vault.
    Closed,
    /// The file is not a vault the kept identity opens.
    Unreadable(VaultError),
    /// A read or a write of the disk failed.
    Disk(anyhow::Error),
}

/// One read-modify-write of a vault at a time in this daemon, so a verb and a capture never
/// lose each other's change.
static WRITES: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The body of the open vault of `checkout`.
pub(crate) fn read_open(checkout: &Path, keys: &KeyStore) -> Result<Body, BodyError> {
    load(checkout, keys).map(|(_, _, body)| body)
}

fn load(checkout: &Path, keys: &KeyStore) -> Result<(Vec<u8>, pq::Identity, Body), BodyError> {
    let path = checkout.join(FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(BodyError::Missing),
        Err(e) => {
            let e = anyhow::Error::new(e).context(format!("reading {}", path.display()));
            return Err(BodyError::Disk(e));
        }
    };
    let identity = keys
        .identity(checkout)
        .map_err(BodyError::Disk)?
        .ok_or(BodyError::Closed)?;
    let body = format::read_body(&bytes, &identity).map_err(BodyError::Unreadable)?;
    Ok((bytes, identity, body))
}

/// Runs `change` on the body of the open vault of `checkout`, and writes the vault file again
/// when the body changed.
pub(crate) fn change<T>(
    checkout: &Path,
    keys: &KeyStore,
    change: impl FnOnce(&mut Body) -> T,
) -> Result<(Body, T), BodyError> {
    let _one = lock(&WRITES);
    let (bytes, identity, mut body) = load(checkout, keys)?;
    let before = body.clone();
    let out = change(&mut body);
    if body != before {
        let written =
            format::write_body(&bytes, &identity, &body).map_err(BodyError::Unreadable)?;
        replace(&checkout.join(FILE_NAME), &written).map_err(BodyError::Disk)?;
    }
    Ok((body, out))
}

/// Replaces `path` with `bytes`: they go to a synced sibling file that is then renamed over it,
/// so a reader never sees half a vault.
fn replace(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = crate::owner_only::temp_sibling(path)?;
    let written = std::fs::File::create_new(&tmp)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, path))
        .with_context(|| format!("writing {}", path.display()));
    if written.is_err() {
        if let Err(rm) = std::fs::remove_file(&tmp) {
            tracing::warn!(error = %rm, "could not remove {}", tmp.display());
        }
    }
    written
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

pub(crate) fn read_file(path: &Path) -> std::io::Result<FileNow> {
    let content = std::fs::read(path)?;
    let executable = is_executable(&std::fs::metadata(path)?);
    Ok(FileNow {
        content,
        executable,
    })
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

/// A vault whose current values leave no room for a file: an attention item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FullVault {
    /// The key store id of the vault: it names the vault without a `/`.
    pub(crate) id: String,
    pub(crate) repo: Option<String>,
    /// The first entry that did not fit.
    pub(crate) path: String,
    /// RFC 3339: the first refused capture.
    pub(crate) since: String,
}

/// The full vaults, with the entries each one refused.
static FULL: Mutex<BTreeMap<PathBuf, (FullVault, BTreeSet<String>)>> = Mutex::new(BTreeMap::new());
/// How many earlier versions each vault dropped to fit since the daemon started.
static DROPPED: Mutex<BTreeMap<PathBuf, usize>> = Mutex::new(BTreeMap::new());

/// Every vault a capture found full and that is still full.
pub(crate) fn full_vaults() -> Vec<FullVault> {
    lock(&FULL).values().map(|(full, _)| full.clone()).collect()
}

/// Records whether the entry `path` of the vault of `key` is refused because the vault is full.
fn note_full(key: &Path, repo: Option<&str>, path: &str, refused: bool) {
    let mut full = lock(&FULL);
    if refused {
        let (_, paths) = full.entry(key.to_path_buf()).or_insert_with(|| {
            let id = keystore::vault_id(key);
            let vault = FullVault {
                id,
                repo: repo.map(str::to_owned),
                path: path.to_owned(),
                since: now(),
            };
            (vault, BTreeSet::new())
        });
        paths.insert(path.to_owned());
        return;
    }
    if let Some((_, paths)) = full.get_mut(key) {
        paths.remove(path);
        if paths.is_empty() {
            full.remove(key);
        }
    }
}

/// The entry `path` left the vault of `checkout`: it no longer keeps the vault full.
pub(crate) fn forget(checkout: &Path, path: &str) {
    note_full(&key_of(checkout), None, path, false);
}

pub(crate) fn add_dropped(checkout: &Path, dropped: usize) {
    if dropped > 0 {
        *lock(&DROPPED).entry(key_of(checkout)).or_default() += dropped;
    }
}

pub(crate) fn dropped(checkout: &Path) -> usize {
    lock(&DROPPED).get(&key_of(checkout)).copied().unwrap_or(0)
}

/// What a capture did with one entry.
enum Outcome {
    Kept(Captured, usize),
    Refused(EntryError),
    Missing,
    Unreadable(std::io::Error),
}

fn capture_one(body: &mut Body, checkout: &Path, path: &str, time: &str) -> Outcome {
    match read_file(&checkout.join(path)) {
        Ok(file) => match entries::capture(body, path, file.snapshot(time)) {
            Ok(captured) => Outcome::Kept(captured, file.content.len()),
            Err(e) => Outcome::Refused(e),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            entries::mark_missing(body, path);
            Outcome::Missing
        }
        Err(e) => Outcome::Unreadable(e),
    }
}

/// The folder of an entry path, as the watcher names it: `""` for the checkout root.
fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The paths of the entries of the checkout in `dir`, or in every folder.
fn paths_in(body: &Body, dir: Option<&str>) -> Vec<String> {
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
        Outcome::Unreadable(e) => {
            tracing::warn!(path, error = %e, "could not read a file of the vault");
        }
    }
}

/// The capture of the open vaults of one daemon store.
pub(crate) struct Capture {
    keys: KeyStore,
    registry_path: PathBuf,
    watchers: WatcherManager,
    quiet: Duration,
    runtime: tokio::runtime::Handle,
    followed: Mutex<BTreeMap<PathBuf, Followed>>,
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
    /// entries. A vault that is gone or closed is no longer watched.
    pub(crate) fn follow(self: &Arc<Self>, checkout: &Path) {
        let key = key_of(checkout);
        let repo = self.repo_of(&key);
        let dirs = self.scan(&key, repo.as_deref(), None);
        self.watch(&key, repo.as_deref(), dirs.unwrap_or_default());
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
        match changed {
            Ok((body, outcomes)) => {
                for (path, outcome) in outcomes {
                    report(key, repo, &path, outcome);
                }
                Some(dirs_of(&body))
            }
            Err(BodyError::Missing | BodyError::Closed) => None,
            Err(e) => {
                tracing::warn!(error = ?e, "the vault capture could not read the vault");
                None
            }
        }
    }

    /// The registry key of the repo that holds `checkout`: the deepest registered folder.
    fn repo_of(&self, checkout: &Path) -> Option<String> {
        let store = registry::load_from(&self.registry_path).ok()?;
        let roots = store
            .repos
            .iter()
            .filter_map(|(slug, e)| Some((slug, std::fs::canonicalize(&e.path).ok()?)));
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
            );
            state.task = Some(self.runtime.spawn(task));
        }
    }
}
