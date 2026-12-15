//! The state file of the vault space, `cloud-vaults.json` in the daemon store: the switch of
//! the sends after each change, the excluded vaults, and what the last send of each vault did.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use anyhow::Context;
use serde::{Deserialize, Serialize};

use super::super::capture::lock;
use super::super::format::VaultId;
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
