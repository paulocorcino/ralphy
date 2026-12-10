//! Files outside the checkout: an entry with the anchor `absolute` keeps a file of this host by
//! its absolute path. A vault file can come from another host and name any path, so this host
//! keeps its own list of the outside paths the operator added here, in the key store. Capture,
//! the watch and a restore to the entry's own path follow an absolute entry only when its path
//! is on that list; any other absolute entry is kept as it is and listed.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use tokio::task::JoinHandle;

use super::body::{Anchor, Body};
use super::capture::{self, nudged, Capture, FileNow, ReadError};
use super::entries::{self, Captured, EntryError, Snapshot};
use super::keystore::KeyStore;
use super::verbs::opens_as;
use super::FILE_NAME;
use crate::dir_list::is_network_path;

/// The watched folders outside the checkout of each followed vault, with the task that reads
/// the nudges of each folder.
pub(super) type Watches = Mutex<BTreeMap<PathBuf, BTreeMap<PathBuf, JoinHandle<()>>>>;

/// Whether the entry path `raw` names a file outside the checkout: an absolute path.
pub(crate) fn is_outside(raw: &str) -> bool {
    Path::new(raw).is_absolute()
}

/// `raw` when it is an absolute path the vault may keep: a local path with no control
/// character and no `..`, no `.git` folder in it, and not a vault file.
pub(crate) fn outside_path(raw: &str) -> Option<&str> {
    let path = Path::new(raw);
    let local = path.is_absolute() && !is_network_path(path) && !raw.contains(char::is_control);
    (local && is_entry_path(path)).then_some(raw)
}

fn is_entry_path(path: &Path) -> bool {
    let climbs = path.components().any(|part| part == Component::ParentDir);
    let names: Vec<String> = path.components().filter_map(name_of).collect();
    let in_git = names.iter().any(|name| opens_as(name, ".git"));
    let vault_file = names.last().is_some_and(|name| opens_as(name, FILE_NAME));
    !climbs && !in_git && !vault_file && !names.is_empty()
}

fn name_of(part: Component<'_>) -> Option<String> {
    match part {
        Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
        Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => {
            None
        }
    }
}

/// The file `raw` names, resolved through its links: the absolute path an entry keeps. The
/// rule of [`outside_path`] holds for where it leads too.
pub(crate) fn resolve(raw: &str) -> Result<String, ReadError> {
    let resolved = plain(&std::fs::canonicalize(raw)?);
    outside_path(&resolved)
        .map(str::to_owned)
        .ok_or(ReadError::Escape)
}

/// A canonical path without the Windows verbatim prefix, which is not a path an operator types.
pub(super) fn plain(canonical: &Path) -> String {
    let text = canonical.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

/// The checkout path of the resolved file `resolved`, when it is inside `checkout`.
pub(crate) fn inside(checkout: &Path, resolved: &str) -> Result<Option<String>, ReadError> {
    let root = plain(&std::fs::canonicalize(checkout)?);
    let Ok(rel) = Path::new(resolved).strip_prefix(root) else {
        return Ok(None);
    };
    let names: Vec<String> = rel.components().filter_map(name_of).collect();
    Ok(Some(names.join("/")))
}

/// The outside file at `path`, read only when the path keeps the rule of [`outside_path`] and
/// still resolves to itself: a link swapped in for the file or a folder above it is not read.
pub(crate) fn read(path: &str) -> Result<FileNow, ReadError> {
    let allowed = outside_path(path).ok_or(ReadError::Escape)?;
    if plain(&std::fs::canonicalize(allowed)?) != allowed {
        tracing::warn!(
            path,
            "a link now stands at an outside vault file; it is not read"
        );
        return Err(ReadError::Escape);
    }
    capture::read_file(Path::new(allowed))
}

/// Adds the outside file `path` as an absolute entry, or captures it when the vault has it.
pub(crate) fn add(body: &mut Body, path: &str, file: Snapshot<'_>) -> Result<Captured, EntryError> {
    let added = entries::add(body, path, file)?;
    if let Some(entry) = body.entries.iter_mut().find(|e| e.path == path) {
        entry.anchor = Anchor::Absolute;
    }
    Ok(added)
}

/// This host follows the outside file `path` of the vault of `checkout` from now on.
pub(crate) fn keep_following(keys: &KeyStore, checkout: &Path, path: &str) -> anyhow::Result<()> {
    let mut paths = keys.outside(checkout)?;
    if paths.iter().any(|p| p == path) {
        return Ok(());
    }
    paths.push(path.to_owned());
    keys.set_outside(checkout, &paths)
}

/// This host no longer follows the outside file `path` of the vault of `checkout`.
pub(crate) fn stop_following(keys: &KeyStore, checkout: &Path, path: &str) -> anyhow::Result<()> {
    let mut paths = keys.outside(checkout)?;
    let before = paths.len();
    paths.retain(|p| p != path);
    if paths.len() == before {
        return Ok(());
    }
    keys.set_outside(checkout, &paths)
}

/// Whether this host follows the outside file `path` of the vault of `checkout`.
pub(crate) fn follows(keys: &KeyStore, checkout: &Path, path: &str) -> bool {
    match keys.outside(checkout) {
        Ok(paths) => paths.iter().any(|p| p == path) && outside_path(path).is_some(),
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the list of outside files is unreadable"
            );
            false
        }
    }
}

/// The absolute entries of `body` whose path is on `listed`, this host's list.
fn followed(body: &Body, listed: &[String]) -> Vec<String> {
    let absolute = body.entries.iter().filter(|e| e.anchor == Anchor::Absolute);
    absolute
        .filter(|e| listed.contains(&e.path) && outside_path(&e.path).is_some())
        .map(|e| e.path.clone())
        .collect()
}

/// The folders to watch for the followed outside files of `body`: the folder of each file, or,
/// while that folder is missing, the nearest folder above it, whose nudge tells it appeared.
fn folders_of(body: &Body, listed: &[String]) -> BTreeSet<PathBuf> {
    let paths = followed(body, listed);
    let folders = paths.iter().filter_map(|p| Path::new(p).parent());
    folders.filter_map(watched).collect()
}

/// `folder` when it exists, else the nearest folder above it that exists.
fn watched(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|f| f.is_dir())
        .map(Path::to_path_buf)
}

/// The name of the watch of one outside folder of one vault: a NUL is in no path.
pub(super) fn watch_name(key: &Path, folder: &Path) -> String {
    format!("{}\0outside\0{}", key.display(), folder.display())
}

/// Captures the followed outside files of a vault after a nudge of a watched folder, then
/// moves each watch to the folder it waits for, when that folder appeared or went.
fn scan_nudged(capture: &Arc<Capture>, key: &Path, repo: Option<&str>, _dir: Option<&str>) {
    capture.follow_outside(key, repo);
}

impl Capture {
    /// Captures the outside files of the vault of `key` that this host follows, then watches
    /// the folders that hold them.
    pub(super) fn follow_outside(self: &Arc<Self>, key: &Path, repo: Option<&str>) {
        let folders = self.scan_outside(key, repo);
        self.watch_outside(key, repo, folders.unwrap_or_default());
    }

    /// Captures the followed outside files; returns the folders to watch for them.
    fn scan_outside(&self, key: &Path, repo: Option<&str>) -> Option<BTreeSet<PathBuf>> {
        let listed = match self.keys.outside(key) {
            Ok(listed) => listed,
            Err(e) => {
                tracing::warn!(
                    error = format!("{e:#}"),
                    "the list of outside files is unreadable"
                );
                return None;
            }
        };
        if listed.is_empty() {
            return Some(BTreeSet::new());
        }
        let time = capture::now();
        let changed = capture::change(key, &self.keys, |body| {
            let paths = followed(body, &listed);
            let outcomes: Vec<_> = paths
                .into_iter()
                .map(|path| {
                    let outcome = capture::capture_read(body, &path, read(&path), &time);
                    (path, outcome)
                })
                .collect();
            outcomes
        });
        capture::reported(key, repo, changed).map(|body| folders_of(&body, &listed))
    }

    /// Watches exactly `folders` for the vault of `key`, each with its own nudge task.
    fn watch_outside(self: &Arc<Self>, key: &Path, repo: Option<&str>, folders: BTreeSet<PathBuf>) {
        let mut all = capture::lock(&self.outside);
        let mut held = all.remove(key).unwrap_or_default();
        self.release_outside(key, &mut held, &folders);
        let _entered = self.runtime.enter();
        for folder in folders {
            if let Entry::Vacant(slot) = held.entry(folder) {
                if let Some(task) = self.hold_outside(key, repo, slot.key()) {
                    slot.insert(task);
                }
            }
        }
        if !held.is_empty() {
            all.insert(key.to_path_buf(), held);
        }
    }

    /// Stops the watch of each folder in `held` that is not in `folders`.
    fn release_outside(
        &self,
        key: &Path,
        held: &mut BTreeMap<PathBuf, JoinHandle<()>>,
        folders: &BTreeSet<PathBuf>,
    ) {
        held.retain(|folder, task| {
            let kept = folders.contains(folder);
            if !kept {
                self.watchers.unwatch(&watch_name(key, folder), "");
                task.abort();
            }
            kept
        });
    }

    fn hold_outside(
        self: &Arc<Self>,
        key: &Path,
        repo: Option<&str>,
        folder: &Path,
    ) -> Option<JoinHandle<()>> {
        let rx = match self.watchers.watch(&watch_name(key, folder), folder, "") {
            Ok(rx) => rx,
            Err(e) => {
                tracing::debug!(
                    error = format!("{e:#}"),
                    "a folder outside the checkout is not watched"
                );
                return None;
            }
        };
        let (key, repo) = (key.to_path_buf(), repo.map(str::to_owned));
        let task = nudged(Arc::downgrade(self), key, repo, rx, scan_nudged);
        Some(self.runtime.spawn(task))
    }
}
