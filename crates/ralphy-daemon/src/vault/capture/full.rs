//! The full vaults and the versions dropped to fit: what the capture keeps in memory about
//! the limits of each vault since the daemon started.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::{key_of, lock, now};
use crate::vault::keystore;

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
pub(super) fn note_full(key: &Path, repo: Option<&str>, path: &str, refused: bool) {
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
