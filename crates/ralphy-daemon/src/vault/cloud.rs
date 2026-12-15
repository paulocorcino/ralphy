//! Send now: a new version of the cloud copy of a vault, keyed by its vault id (ADR-0103 D9).
//! Only the encrypted vault bytes and the label of `meta.json` leave the host.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ralphy_cloud_storage::{CloudStorage, Connection, Space, StorageError};
use serde::Serialize;
use serde_json::Value;

use super::capture::{self, lock, BodyError};
use super::format::{self, VaultId};
use super::keystore::KeyStore;
use super::FILE_NAME;

/// The cloud space of the vault copies.
const VAULTS_SPACE: &str = "vaults";

/// Why the last send of a vault failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// The storage provider refused or could not be reached.
    Failed,
    /// The storage provider account has no room left.
    QuotaFull,
    /// The cloud copy has two heads or more: versions sent from one parent (ADR-0103 D11).
    Conflict,
    /// A change of the vault has waited [`pending::PENDING_ALERT_AFTER`] and no daemon sent it.
    NoSender,
}

/// A vault whose last send failed: an attention request until a good send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SendProblem {
    pub(crate) vault_id: String,
    pub(crate) checkout: PathBuf,
    pub(crate) problem: Problem,
    pub(crate) error: String,
    /// RFC 3339: the first send that failed this way.
    pub(crate) since: String,
}

/// The vaults whose last send failed since the daemon started, by vault id.
static PROBLEMS: Mutex<BTreeMap<String, SendProblem>> = Mutex::new(BTreeMap::new());

/// Every vault whose last send failed, then every vault whose cloud copy is in conflict, then
/// every vault of the registry at `registry_path` whose change waits too long in the daemon
/// store `store`. A daemon that sends by itself sends a waiting change instead.
pub(crate) fn send_problems(store: &Path, registry_path: &Path) -> Vec<SendProblem> {
    send_problems_with(store, registry_path, schedule::running())
}

/// [`send_problems`] with the scheduler `scheduler` of the daemon.
fn send_problems_with(
    store: &Path,
    registry_path: &Path,
    scheduler: Option<&Arc<schedule::Scheduler>>,
) -> Vec<SendProblem> {
    let mut problems: Vec<SendProblem> = lock(&PROBLEMS).values().cloned().collect();
    problems.extend(history::conflicts());
    let now = jiff::Timestamp::now();
    problems.extend(pending::not_sent(store, registry_path, scheduler, now));
    problems
}

/// What a failed send of the vault space means for its request.
fn problem_of(e: &StorageError) -> Problem {
    match e {
        StorageError::QuotaFull => Problem::QuotaFull,
        StorageError::NotConnected
        | StorageError::NotFound
        | StorageError::Refused(_)
        | StorageError::Unreachable(_)
        | StorageError::BadAnswer(_) => Problem::Failed,
    }
}

/// Keeps what the send of the vault `id` did: a failure, with its words, until the next good
/// send.
pub(in crate::vault) fn note_problem(
    id: VaultId,
    checkout: &Path,
    failed: Option<(Problem, String)>,
    now: jiff::Timestamp,
) {
    let mut problems = lock(&PROBLEMS);
    let Some((problem, error)) = failed else {
        problems.remove(&id.to_string());
        return;
    };
    let since = problems
        .get(&id.to_string())
        .filter(|old| old.problem == problem)
        .map_or_else(|| now.to_string(), |old| old.since.clone());
    let noted = SendProblem {
        vault_id: id.to_string(),
        checkout: checkout.to_path_buf(),
        problem,
        error,
        since,
    };
    problems.insert(id.to_string(), noted);
}

/// Excludes the vault of `checkout` from the sends after each change, or takes it back. Its
/// cloud copy stays as it is.
pub(super) fn exclude(checkout: &Path, store: &Path, excluded: bool) -> Result<(), SendError> {
    let (id, _) = vault_with_id(checkout, &KeyStore::in_store(store))?;
    let set = update(store, |states| {
        if excluded {
            states.excluded.insert(id.to_string());
        } else {
            states.excluded.remove(&id.to_string());
        }
    });
    set.map_err(SendError::Disk)
}

/// Whether this daemon sends its vaults by itself: its storage provider is connected. A failed
/// `status` counts as connected, so the send runs and its failure is recorded (ADR-0103
/// amendment 2026-12-14: a daemon with no connection is sent for by its main daemon).
pub(crate) fn sends_by_itself(storage: &dyn CloudStorage) -> bool {
    match storage.status() {
        Ok(Connection::Connected { .. }) | Err(_) => true,
        Ok(Connection::Disconnected | Connection::Waiting { .. } | Connection::CodeExpired) => {
            false
        }
    }
}

/// Sends the vault of `checkout` as [`send`] does, unless the vault space is off or the vault
/// is excluded: then nothing is read, written or sent, and the reply is `None`. The caller
/// checks that this daemon sends by itself.
pub(super) fn send_if_allowed(
    storage: &dyn CloudStorage,
    checkout: &Path,
    store: &Path,
    host: &str,
    now: jiff::Timestamp,
) -> Result<Option<Value>, SendError> {
    let states = read_states(store);
    if !states.vault_space {
        return Ok(None);
    }
    let id = file_vault_id(checkout);
    if id.is_some_and(|id| states.excluded.contains(&id.to_string())) {
        return Ok(None);
    }
    send(storage, checkout, store, host, now).map(Some)
}

/// Why a send did not reach the storage provider.
#[derive(Debug)]
pub(super) enum SendError {
    /// The vault file could not be read, or a version 1 vault could not get its id.
    Body(BodyError),
    /// The state file could not be written.
    Disk(anyhow::Error),
}

/// Sends the vault of `checkout` as a new version of its cloud copy, and records the result in
/// the daemon store `store`. A failure of the provider is recorded, not returned.
pub(super) fn send(
    storage: &dyn CloudStorage,
    checkout: &Path,
    store: &Path,
    host: &str,
    now: jiff::Timestamp,
) -> Result<Value, SendError> {
    let (id, bytes) = vault_with_id(checkout, &KeyStore::in_store(store))?;
    let before = read_states(store).vaults.remove(&id.to_string());
    let pending = VaultSpace::pending(before.as_ref());
    let parent = pending.last_version.clone();
    record(store, id, pending)?;
    let label = Label::of(checkout, host, now);
    let sent = send_bytes(storage, id, &bytes, &label, parent.as_deref());
    let failed = sent.as_ref().err().map(|e| (problem_of(e), e.to_string()));
    note_problem(id, checkout, failed, now);
    let recorded = match sent {
        Ok(name) => {
            let hash = state::hash_of(&bytes);
            let sent = state::Sent {
                version: &name,
                at: now,
                hash: &hash,
            };
            let recorded = state::record_sent(store, checkout, id, &sent);
            history::note_conflict(storage, id, checkout, now);
            recorded
        }
        Err(e) => state::record_failed(store, id, e.to_string()),
    };
    recorded.map_err(SendError::Disk)?;
    Ok(cloud_object(true, checkout, store))
}

/// The `cloud` object of `vault.state`: whether a send of the vault space can happen, and what
/// the last send of the vault of `checkout` did. A daemon with no storage provider has a
/// recorded send only from its main daemon, so a record makes it available too.
pub(super) fn cloud_object(has_provider: bool, checkout: &Path, store: &Path) -> Value {
    let id = file_vault_id(checkout).map(|id| id.to_string());
    let mut states = read_states(store);
    let space = id.as_ref().and_then(|id| states.vaults.remove(id));
    let cloud = CloudObject {
        available: has_provider || space.is_some(),
        vault_space: states.vault_space,
        excluded: id.as_ref().is_some_and(|id| states.excluded.contains(id)),
        vault_id: id,
        state: space
            .as_ref()
            .map_or(ShownState::None, |s| ShownState::Last(s.state)),
        sent_at: space.as_ref().and_then(|s| s.sent_at.clone()),
        error: space.as_ref().and_then(|s| s.error.clone()),
        pending_since: space.and_then(|s| s.pending_since),
        conflict: file_vault_id(checkout).map_or_default(history::noted),
    };
    serde_json::to_value(cloud).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "the cloud object could not be encoded");
        Value::Null
    })
}

/// The `cloud` object of the `vault.state` reply.
#[derive(Serialize)]
struct CloudObject {
    available: bool,
    vault_space: bool,
    excluded: bool,
    vault_id: Option<String>,
    state: ShownState,
    sent_at: Option<String>,
    error: Option<String>,
    /// RFC 3339: the first change that waits for a send.
    pending_since: Option<String>,
    /// The heads of the cloud copy when it has two or more; empty with one.
    conflict: Vec<history::Head>,
}

/// `none` before the first send, else what the last send did.
#[derive(Serialize)]
#[serde(untagged)]
enum ShownState {
    #[serde(serialize_with = "none_text")]
    None,
    Last(SendState),
}

fn none_text<S: serde::Serializer>(s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str("none")
}

/// The vault id the file of the vault of `checkout` holds, if it can be read and has one. A
/// read that fails for another reason than a missing file is logged at debug.
pub(super) fn file_vault_id(checkout: &Path) -> Option<VaultId> {
    let path = checkout.join(FILE_NAME);
    match std::fs::read(&path) {
        Ok(bytes) => id_in(&bytes, path.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            tracing::debug!(error = %e, "the vault file {} could not be read", path.display());
            None
        }
    }
}

/// The vault id `bytes` hold: `None` for a version 1 vault, and for bytes with no vault header,
/// which is logged at debug with `what`, the place the bytes came from.
pub(super) fn id_in(bytes: &[u8], what: impl std::fmt::Display) -> Option<VaultId> {
    match format::vault_id(bytes) {
        Ok(id) => id,
        Err(e) => {
            tracing::debug!(error = %e, "no vault header in {what}");
            None
        }
    }
}

/// The vault id and the bytes of the vault of `checkout`. A version 1 vault has no id: it is
/// written once through the vault write, which gives it one.
fn vault_with_id(checkout: &Path, keys: &KeyStore) -> Result<(VaultId, Vec<u8>), SendError> {
    let bytes = read_vault(checkout)?;
    if let Some(id) =
        format::vault_id(&bytes).map_err(|e| SendError::Body(BodyError::Unreadable(e)))?
    {
        return Ok((id, bytes));
    }
    capture::rewrite(checkout, keys, |bytes, identity| {
        let body = format::read_body(bytes, identity)?;
        format::write_body(bytes, identity, &body)
    })
    .map_err(SendError::Body)?;
    let bytes = read_vault(checkout)?;
    match format::vault_id(&bytes) {
        Ok(Some(id)) => Ok((id, bytes)),
        Ok(None) => Err(SendError::Disk(anyhow::anyhow!(
            "the vault got no vault id"
        ))),
        Err(e) => Err(SendError::Body(BodyError::Unreadable(e))),
    }
}

fn read_vault(checkout: &Path) -> Result<Vec<u8>, SendError> {
    let path = checkout.join(FILE_NAME);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(SendError::Body(BodyError::Missing))
        }
        Err(e) => {
            let e = anyhow::Error::new(e).context(format!("reading {}", path.display()));
            Err(SendError::Body(BodyError::Disk(e)))
        }
    }
}

/// Deletes every object of the cloud copy `copy`, on the operator's word (ADR-0103 D13); a
/// vault in a checkout and `cloud-vaults.json` stay. Returns how many objects went.
pub(crate) fn delete_copy(storage: &dyn CloudStorage, copy: &str) -> Result<usize, CopyError> {
    if !install::is_plain_name(copy) {
        return Err(CopyError::BadName);
    }
    let space = Space::new(VAULTS_SPACE)?;
    let objects = storage.list(&space, &format!("{copy}/"))?;
    if objects.is_empty() {
        return Err(CopyError::NotFound);
    }
    for object in &objects {
        storage.delete(&space, &object.key)?;
    }
    Ok(objects.len())
}

mod copies;
mod for_main;
mod install;
mod pending;
mod state;
mod version;

use state::{read_states, record, update, SendState, VaultSpace};
pub(crate) use state::{set_vault_space, vault_space};
use version::{send_bytes, Label};
#[cfg(test)]
use {state::STATE_FILE, version::without_credentials};
mod opened;

pub(crate) use copies::{list as list_copies, CloudCopy};
pub(crate) use for_main::{
    bytes_for_main, record_result, send_for_peer, vault_list, ListedState, NotRecorded, PeerVault,
    SendResult, VaultBytes, VaultList, Withheld,
};
pub(crate) use install::{
    install_bytes, install_into, version_bytes, Existing, GivenVersion, InstallError, Installed,
};
pub(crate) use opened::{
    checkout_of, write_entry, CopyError, EntryContent, EntryRestored, OpenedCopies, OpenedEntry,
};
mod history;
pub(super) mod schedule;

pub(super) use history::{look_for_conflict, pick, PickError};

#[cfg(test)]
mod tests;
