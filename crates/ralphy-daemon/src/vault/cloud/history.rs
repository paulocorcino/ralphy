//! The versions of a cloud copy (ADR-0103 D11, D13): its heads, the rotation that keeps the
//! newest, the conflict of two heads, and the pick that resolves it. These are the only
//! deletes Ralphy makes in the storage provider.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ralphy_cloud_storage::{CloudStorage, Key, Object, Space, StorageError};
use serde::Serialize;

use super::super::capture::lock;
use super::super::format::VaultId;
use super::{file_vault_id, update, Problem, SendProblem, VaultSpace, VAULTS_SPACE};

/// How many of the newest versions of a cloud copy the rotation keeps. A head is never
/// deleted, so a conflict is never rotated away.
pub(crate) const KEPT_VERSIONS: usize = 5;

/// One version of a cloud copy, as the storage provider lists it.
#[derive(Debug, Clone)]
struct Version {
    key: Key,
    /// `<utc>-<host>-<random>.vault`: names sort by time.
    name: String,
    host: String,
    /// The name of the version this one was made from; empty for the first.
    parent: String,
    created: jiff::Timestamp,
}

impl Version {
    fn of(object: Object) -> Version {
        let name = object.key.as_str().rsplit('/').next().unwrap_or_default();
        Version {
            name: name.to_owned(),
            host: object.meta.get("host").unwrap_or_default().to_owned(),
            parent: object.meta.get("parent").unwrap_or_default().to_owned(),
            created: object.created,
            key: object.key,
        }
    }
}

/// A head of a cloud copy in conflict: the `conflict` field of the `cloud` object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Head {
    pub(crate) version: String,
    pub(crate) host: String,
    /// RFC 3339.
    pub(crate) created: String,
}

/// A conflict found in the cloud copy of a vault.
struct Noted {
    checkout: PathBuf,
    heads: Vec<Head>,
    since: String,
}

/// The cloud copies found in conflict since the daemon started, by vault id.
static CONFLICTS: Mutex<BTreeMap<String, Noted>> = Mutex::new(BTreeMap::new());

/// Every vault whose cloud copy is in conflict, as an attention request's source.
pub(super) fn conflicts() -> Vec<SendProblem> {
    lock(&CONFLICTS)
        .iter()
        .map(|(id, noted)| SendProblem {
            vault_id: id.clone(),
            checkout: noted.checkout.clone(),
            problem: Problem::Conflict,
            error: hosts_text(&noted.heads),
            since: noted.since.clone(),
        })
        .collect()
}

/// The hosts of `heads`, for the text of the request.
fn hosts_text(heads: &[Head]) -> String {
    let hosts: Vec<&str> = heads.iter().map(|h| h.host.as_str()).collect();
    format!(
        "the cloud copy has {} versions to choose from, made by {}",
        heads.len(),
        hosts.join(", ")
    )
}

/// The heads of the cloud copy of `id` in conflict, as last found; empty with one head.
pub(super) fn noted(id: VaultId) -> Vec<Head> {
    lock(&CONFLICTS)
        .get(&id.to_string())
        .map_or_default(|noted| noted.heads.clone())
}

fn vaults_space() -> Result<Space, StorageError> {
    Space::new(VAULTS_SPACE)
}

/// The versions of the cloud copy of `id`.
fn versions(storage: &dyn CloudStorage, id: VaultId) -> Result<Vec<Version>, StorageError> {
    let listed = storage.list(&vaults_space()?, &format!("{id}/versions/"))?;
    Ok(listed.into_iter().map(Version::of).collect())
}

/// The versions that no other version names as its parent, oldest first.
fn heads(versions: &[Version]) -> Vec<&Version> {
    let parents: BTreeSet<&str> = versions.iter().map(|v| v.parent.as_str()).collect();
    let mut heads: Vec<&Version> = versions
        .iter()
        .filter(|v| !parents.contains(v.name.as_str()))
        .collect();
    heads.sort_by(|a, b| a.name.cmp(&b.name));
    heads
}

/// The versions the rotation deletes: older than the newest [`KEPT_VERSIONS`], and no head.
fn past_the_kept(versions: &[Version]) -> Vec<&Version> {
    let heads: BTreeSet<&str> = heads(versions).iter().map(|v| v.name.as_str()).collect();
    let mut newest: Vec<&Version> = versions.iter().collect();
    newest.sort_by(|a, b| b.name.cmp(&a.name));
    newest
        .into_iter()
        .skip(KEPT_VERSIONS)
        .filter(|v| !heads.contains(v.name.as_str()))
        .rev()
        .collect()
}

/// Keeps what the versions `listed` of the cloud copy of `id` say: a conflict with two heads
/// or more, none with one.
fn note(id: VaultId, checkout: &Path, listed: &[Version], now: jiff::Timestamp) {
    let heads: Vec<Head> = heads(listed)
        .into_iter()
        .map(|v| Head {
            version: v.name.clone(),
            host: v.host.clone(),
            created: v.created.to_string(),
        })
        .collect();
    let mut conflicts = lock(&CONFLICTS);
    if heads.len() < 2 {
        conflicts.remove(&id.to_string());
        return;
    }
    let since = conflicts
        .get(&id.to_string())
        .map_or_else(|| now.to_string(), |old| old.since.clone());
    let checkout = checkout.to_path_buf();
    conflicts.insert(
        id.to_string(),
        Noted {
            checkout,
            heads,
            since,
        },
    );
}

/// After a good send of the vault `id`: deletes the versions past the kept ones. A head is
/// never deleted, so a conflict stays to be noted. A failure is logged and the send stays
/// good: the next send tries again.
pub(super) fn rotate(storage: &dyn CloudStorage, id: VaultId) {
    let listed = match versions(storage, id) {
        Ok(listed) => listed,
        Err(e) => {
            tracing::warn!(error = %e, "the versions of a cloud copy could not be listed");
            return;
        }
    };
    let Ok(space) = vaults_space() else {
        return;
    };
    for old in past_the_kept(&listed) {
        if let Err(e) = storage.delete(&space, &old.key) {
            tracing::warn!(error = %e, version = %old.name, "an old version was not deleted");
        }
    }
}

/// After a good send of the vault `id` from `checkout` of this daemon: notes a conflict of its
/// cloud copy. A failed list keeps what was found before.
pub(super) fn note_conflict(
    storage: &dyn CloudStorage,
    id: VaultId,
    checkout: &Path,
    now: jiff::Timestamp,
) {
    match versions(storage, id) {
        Ok(listed) => note(id, checkout, &listed, now),
        Err(e) => tracing::warn!(error = %e, "the versions of a cloud copy could not be listed"),
    }
}

/// Lists the cloud copy of the vault of `checkout`, so `vault.state` shows a conflict. A
/// failed list keeps what was found before.
pub(in crate::vault) fn look_for_conflict(storage: &dyn CloudStorage, checkout: &Path) {
    let Some(id) = file_vault_id(checkout) else {
        return;
    };
    match versions(storage, id) {
        Ok(listed) => note(id, checkout, &listed, jiff::Timestamp::now()),
        Err(e) => tracing::debug!(error = %e, "the versions of a cloud copy could not be listed"),
    }
}

/// Why a pick of a version of a cloud copy did nothing, or stopped.
#[derive(Debug)]
pub(in crate::vault) enum PickError {
    /// The vault has no id, or the version is not a head of its cloud copy.
    NotAHead,
    Storage(StorageError),
    Disk(anyhow::Error),
}

/// Keeps the head `version` of the cloud copy of the vault of `checkout`, deletes its other
/// heads and only them, and makes it the parent of the next send. A version that is not a
/// head is refused before any delete.
pub(in crate::vault) fn pick(
    storage: &dyn CloudStorage,
    checkout: &Path,
    store: &Path,
    version: &str,
) -> Result<(), PickError> {
    let id = file_vault_id(checkout).ok_or(PickError::NotAHead)?;
    let listed = versions(storage, id).map_err(PickError::Storage)?;
    let losing = losing_heads(&listed, version)?;
    let space = vaults_space().map_err(PickError::Storage)?;
    for key in &losing {
        storage.delete(&space, key).map_err(PickError::Storage)?;
    }
    let left: Vec<Version> = listed
        .into_iter()
        .filter(|v| !losing.contains(&v.key))
        .collect();
    note(id, checkout, &left, jiff::Timestamp::now());
    let picked = update(store, |states| {
        let space = states
            .vaults
            .entry(id.to_string())
            .or_insert_with(|| VaultSpace::picked(version));
        space.last_version = Some(version.to_owned());
    });
    picked.map_err(PickError::Disk)
}

/// The keys of the heads other than `version`, or `NotAHead` when `version` is no head.
fn losing_heads(listed: &[Version], version: &str) -> Result<Vec<Key>, PickError> {
    let heads = heads(listed);
    if !heads.iter().any(|h| h.name == version) {
        return Err(PickError::NotAHead);
    }
    Ok(heads
        .into_iter()
        .filter(|h| h.name != version)
        .map(|h| h.key.clone())
        .collect())
}

#[cfg(test)]
mod tests;
