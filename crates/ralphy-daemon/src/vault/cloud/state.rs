//! The state file of the vault space, `cloud-vaults.json` in the daemon store: the switch of
//! the sends after each change, the excluded vaults, and what the last send of each vault did.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::super::capture::lock;
use super::super::format::VaultId;
use super::super::FILE_NAME;
use super::SendError;
use crate::owner_only::write_owner_only;

/// The file of the daemon store that says what each vault space last did.
pub(super) const STATE_FILE: &str = "cloud-vaults.json";

/// What the last send of a vault did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::vault) enum SendState {
    Sent,
    Pending,
    Failed,
}

/// The state of one vault space, as `cloud-vaults.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::vault) struct VaultSpace {
    pub(in crate::vault) state: SendState,
    pub(in crate::vault) sent_at: Option<String>,
    pub(in crate::vault) last_version: Option<String>,
    pub(in crate::vault) error: Option<String>,
    /// The SHA-256 of the vault bytes of the last recorded send, in lowercase hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::vault) sent_hash: Option<String>,
    /// RFC 3339: the first change no send has carried yet, on a daemon with no connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::vault) pending_since: Option<String>,
}

impl VaultSpace {
    /// A send that started after `before`: what the last send did stays until this one ends.
    pub(super) fn pending(before: Option<&VaultSpace>) -> VaultSpace {
        VaultSpace {
            state: SendState::Pending,
            sent_at: before.and_then(|s| s.sent_at.clone()),
            last_version: before.and_then(|s| s.last_version.clone()),
            error: None,
            sent_hash: before.and_then(|s| s.sent_hash.clone()),
            pending_since: before.and_then(|s| s.pending_since.clone()),
        }
    }

    /// A send after `before` that failed with `error`.
    fn failed(before: Option<&VaultSpace>, error: String) -> VaultSpace {
        VaultSpace {
            state: SendState::Failed,
            error: Some(error),
            ..VaultSpace::pending(before)
        }
    }

    /// A vault with no recorded send whose next parent the operator picked.
    pub(super) fn picked(version: &str) -> VaultSpace {
        VaultSpace {
            state: SendState::Sent,
            sent_at: None,
            last_version: Some(version.to_owned()),
            error: None,
            sent_hash: None,
            pending_since: None,
        }
    }
}

/// `vault_space` is the operator's switch of the sends after each change; `excluded` holds the
/// vault ids that are never sent by them. Both are read at each send.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct StateFile {
    version: u32,
    #[serde(default)]
    pub(super) vault_space: bool,
    #[serde(default)]
    pub(super) excluded: BTreeSet<String>,
    #[serde(default)]
    pub(super) vaults: BTreeMap<String, VaultSpace>,
}

/// One read-modify-write of the state file at a time, so a send never undoes a switch.
static STATE_WRITES: Mutex<()> = Mutex::new(());

/// Whether the vaults of the daemon store `store` are sent after each change.
pub(crate) fn vault_space(store: &Path) -> bool {
    read_states(store).vault_space
}

/// Turns the sends after each change on or off.
pub(crate) fn set_vault_space(store: &Path, on: bool) -> anyhow::Result<()> {
    update(store, |states| states.vault_space = on)
}

/// The state file, or an empty one when it is missing or unreadable.
pub(super) fn read_states(store: &Path) -> StateFile {
    let path = store.join(STATE_FILE);
    let Ok(text) = std::fs::read(&path) else {
        return StateFile::default();
    };
    serde_json::from_slice(&text).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "{} is unreadable; it is read as empty", path.display());
        StateFile::default()
    })
}

/// The SHA-256 of the vault bytes `bytes`, in lowercase hex, as a send records it.
pub(in crate::vault) fn hash_of(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

/// A good send: the version it wrote, when it ended, and the SHA-256 of the bytes it sent.
pub(in crate::vault) struct Sent<'a> {
    pub(in crate::vault) version: &'a str,
    pub(in crate::vault) at: jiff::Timestamp,
    pub(in crate::vault) hash: &'a str,
}

/// Records the good send `sent` of the vault `id` of `checkout`. Its version becomes the
/// parent of the next send. A change that waits ends only when `sent` carried the bytes the
/// vault file holds now: the hash decides, whichever of a send and a change came last.
pub(in crate::vault) fn record_sent(
    store: &Path,
    checkout: &Path,
    id: VaultId,
    sent: &Sent<'_>,
) -> anyhow::Result<()> {
    let carried_the_file = file_hash(checkout).as_deref() == Some(sent.hash);
    update(store, |states| {
        let before = states.vaults.get(&id.to_string());
        let pending_since = before
            .and_then(|s| s.pending_since.clone())
            .filter(|_| !carried_the_file);
        let space = VaultSpace {
            state: SendState::Sent,
            sent_at: Some(sent.at.to_string()),
            last_version: Some(sent.version.to_owned()),
            error: None,
            sent_hash: Some(sent.hash.to_owned()),
            pending_since,
        };
        states.vaults.insert(id.to_string(), space);
    })
}

/// The SHA-256 of the vault file of `checkout` now; `None` when it cannot be read.
pub(super) fn file_hash(checkout: &Path) -> Option<String> {
    match std::fs::read(checkout.join(FILE_NAME)) {
        Ok(bytes) => Some(hash_of(&bytes)),
        Err(e) => {
            tracing::debug!(error = %e, "the vault file of {} is unreadable", checkout.display());
            None
        }
    }
}

/// Records a failed send of the vault `id`; what its last good send did stays.
pub(in crate::vault) fn record_failed(
    store: &Path,
    id: VaultId,
    error: String,
) -> anyhow::Result<()> {
    update(store, |states| {
        let before = states.vaults.get(&id.to_string());
        let failed = VaultSpace::failed(before, error);
        states.vaults.insert(id.to_string(), failed);
    })
}

pub(super) fn record(store: &Path, id: VaultId, space: VaultSpace) -> Result<(), SendError> {
    update(store, |states| {
        states.vaults.insert(id.to_string(), space);
    })
    .map_err(SendError::Disk)
}

/// Writes what `change` makes of the state file as it is on the disk now.
pub(super) fn update(store: &Path, change: impl FnOnce(&mut StateFile)) -> anyhow::Result<()> {
    let _one = lock(&STATE_WRITES);
    let mut states = read_states(store);
    change(&mut states);
    states.version = 1;
    let path = store.join(STATE_FILE);
    serde_json::to_vec_pretty(&states)
        .context("encoding the cloud state")
        .and_then(|bytes| write_owner_only(&path, &bytes))
        .with_context(|| format!("writing {}", path.display()))
}
