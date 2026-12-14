//! Send now: a new version of the cloud copy of a vault, keyed by its vault id (ADR-0103 D9).
//! Only the encrypted vault bytes and the label of `meta.json` leave the host.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Context;
use ralphy_cloud_storage::{CloudStorage, Key, Meta, Space, StorageError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::capture::{self, lock, BodyError};
use super::format::{self, VaultId};
use super::keystore::KeyStore;
use super::FILE_NAME;
use crate::owner_only::write_owner_only;

/// The file of the daemon store that says what each vault space last did.
const STATE_FILE: &str = "cloud-vaults.json";
/// The cloud space of the vault copies.
const VAULTS_SPACE: &str = "vaults";

/// What the last send of a vault did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum SendState {
    Sent,
    Pending,
    Failed,
}

/// The state of one vault space, as `cloud-vaults.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct VaultSpace {
    pub(super) state: SendState,
    pub(super) sent_at: Option<String>,
    pub(super) last_version: Option<String>,
    pub(super) error: Option<String>,
}

/// `vault_space` is the operator's switch of the sends after each change; `excluded` holds the
/// vault ids that are never sent by them. Both are read at each send.
#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    version: u32,
    #[serde(default)]
    vault_space: bool,
    #[serde(default)]
    excluded: BTreeSet<String>,
    #[serde(default)]
    vaults: BTreeMap<String, VaultSpace>,
}

/// One read-modify-write of the state file at a time, so a send never undoes a switch.
static STATE_WRITES: Mutex<()> = Mutex::new(());

/// Why the last send of a vault failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// The storage provider refused or could not be reached.
    Failed,
    /// The storage provider account has no room left.
    QuotaFull,
    /// The cloud copy has two heads or more: versions sent from one parent (ADR-0103 D11).
    Conflict,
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

/// Every vault whose last send failed, then every vault whose cloud copy is in conflict.
pub(crate) fn send_problems() -> Vec<SendProblem> {
    let mut problems: Vec<SendProblem> = lock(&PROBLEMS).values().cloned().collect();
    problems.extend(history::conflicts());
    problems
}

/// Keeps what the send of the vault `id` did: a failure until the next good send.
fn note_problem(id: VaultId, checkout: &Path, failed: Option<&StorageError>, now: jiff::Timestamp) {
    let mut problems = lock(&PROBLEMS);
    let Some(e) = failed else {
        problems.remove(&id.to_string());
        return;
    };
    let problem = match e {
        StorageError::QuotaFull => Problem::QuotaFull,
        StorageError::NotConnected
        | StorageError::NotFound
        | StorageError::Refused(_)
        | StorageError::Unreachable(_)
        | StorageError::BadAnswer(_) => Problem::Failed,
    };
    let since = problems
        .get(&id.to_string())
        .filter(|old| old.problem == problem)
        .map_or_else(|| now.to_string(), |old| old.since.clone());
    let noted = SendProblem {
        vault_id: id.to_string(),
        checkout: checkout.to_path_buf(),
        problem,
        error: e.to_string(),
        since,
    };
    problems.insert(id.to_string(), noted);
}

/// Whether the vaults of the daemon store `store` are sent after each change.
pub(crate) fn vault_space(store: &Path) -> bool {
    read_states(store).vault_space
}

/// Turns the sends after each change on or off.
pub(crate) fn set_vault_space(store: &Path, on: bool) -> anyhow::Result<()> {
    update(store, |states| states.vault_space = on)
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

/// Sends the vault of `checkout` as [`send`] does, unless the vault space is off or the vault
/// is excluded: then nothing is read, written or sent, and the reply is `None`.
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
    let last = before.as_ref().and_then(|s| s.last_version.clone());
    let pending = VaultSpace {
        state: SendState::Pending,
        sent_at: before.as_ref().and_then(|s| s.sent_at.clone()),
        last_version: last.clone(),
        error: None,
    };
    record(store, id, pending.clone())?;
    let label = Label::of(checkout, host, now);
    let sent = send_version(storage, id, &bytes, &label, last.as_deref());
    note_problem(id, checkout, sent.as_ref().err(), now);
    let good = sent.is_ok();
    let after = match sent {
        Ok(name) => VaultSpace {
            state: SendState::Sent,
            sent_at: Some(now.to_string()),
            last_version: Some(name),
            error: None,
        },
        Err(e) => VaultSpace {
            state: SendState::Failed,
            error: Some(e.to_string()),
            ..pending
        },
    };
    record(store, id, after)?;
    if good {
        history::after_send(storage, id, checkout, now);
    }
    Ok(cloud_object(true, checkout, store))
}

/// The `cloud` object of `vault.state`: whether a provider is set, and what the last send of
/// the vault of `checkout` did.
pub(super) fn cloud_object(available: bool, checkout: &Path, store: &Path) -> Value {
    let id = file_vault_id(checkout).map(|id| id.to_string());
    let mut states = read_states(store);
    let space = id.as_ref().and_then(|id| states.vaults.remove(id));
    let cloud = CloudObject {
        available,
        vault_space: states.vault_space,
        excluded: id.as_ref().is_some_and(|id| states.excluded.contains(id)),
        vault_id: id,
        state: space
            .as_ref()
            .map_or(ShownState::None, |s| ShownState::Last(s.state)),
        sent_at: space.as_ref().and_then(|s| s.sent_at.clone()),
        error: space.and_then(|s| s.error),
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

/// The vault id the file of the vault of `checkout` holds, if it can be read and has one.
pub(super) fn file_vault_id(checkout: &Path) -> Option<VaultId> {
    let bytes = std::fs::read(checkout.join(FILE_NAME)).ok()?;
    format::vault_id(&bytes).ok().flatten()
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

/// What `meta.json` says about the vault, and the host that sends it.
struct Label {
    folder: String,
    remote: Option<String>,
    host: String,
    now: jiff::Timestamp,
}

impl Label {
    fn of(checkout: &Path, host: &str, now: jiff::Timestamp) -> Label {
        let folder = checkout
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        Label {
            folder: folder.unwrap_or_default(),
            remote: ralphy_git_read::origin_url(checkout).map(|url| without_credentials(&url)),
            host: host.to_owned(),
            now,
        }
    }

    fn meta_json(&self) -> Result<Vec<u8>, StorageError> {
        let meta = json!({
            "version": 1,
            "label": { "folder": self.folder, "remote": self.remote },
            "origin_host": self.host,
            "created": self.now.to_string(),
        });
        serde_json::to_vec(&meta).map_err(|e| StorageError::BadAnswer(e.to_string()))
    }
}

/// `url` with the user and password of its authority removed: `meta.json` leaves the host in
/// plain text, and an origin such as `https://user:token@host/repo` holds a credential.
pub(super) fn without_credentials(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (authority, path) = rest
        .split_once('/')
        .map_or((rest, None), |(a, p)| (a, Some(p)));
    let Some((_, host)) = authority.rsplit_once('@') else {
        return url.to_owned();
    };
    match path {
        Some(path) => format!("{scheme}://{host}/{path}"),
        None => format!("{scheme}://{host}"),
    }
}

/// Writes `meta.json` when the vault space has none, then the new version. Returns the file
/// name of the version.
fn send_version(
    storage: &dyn CloudStorage,
    id: VaultId,
    bytes: &[u8],
    label: &Label,
    parent: Option<&str>,
) -> Result<String, StorageError> {
    let space = Space::new(VAULTS_SPACE)?;
    let meta_key = Key::new(&format!("{id}/meta.json"))?;
    if storage.stat(&space, &meta_key)?.is_none() {
        storage.create(&space, &meta_key, &label.meta_json()?, &Meta::default())?;
    }
    let key = Key::version(&id.to_string(), label.now, &label.host, random())?;
    let name = key
        .as_str()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let host = key_host(&name);
    let pairs = BTreeMap::from([
        ("host".to_owned(), host),
        ("parent".to_owned(), parent.unwrap_or_default().to_owned()),
    ]);
    storage.create(&space, &key, bytes, &Meta::new(pairs)?)?;
    Ok(name)
}

/// The `<host>` part of a version file name `<utc>-<host>-<random>.vault`.
fn key_host(name: &str) -> String {
    let stem = name.strip_suffix(".vault").unwrap_or(name);
    let without_random = stem.rsplit_once('-').map_or(stem, |(rest, _)| rest);
    let host = without_random.split_once('-').map_or("", |(_, host)| host);
    host.to_owned()
}

fn random() -> u32 {
    let [a, b, c, d, ..] = uuid::Uuid::new_v4().into_bytes();
    u32::from_be_bytes([a, b, c, d])
}

/// The state file, or an empty one when it is missing or unreadable.
fn read_states(store: &Path) -> StateFile {
    let path = store.join(STATE_FILE);
    let Ok(text) = std::fs::read(&path) else {
        return StateFile::default();
    };
    serde_json::from_slice(&text).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "{} is unreadable; it is read as empty", path.display());
        StateFile::default()
    })
}

fn record(store: &Path, id: VaultId, space: VaultSpace) -> Result<(), SendError> {
    update(store, |states| {
        states.vaults.insert(id.to_string(), space);
    })
    .map_err(SendError::Disk)
}

/// Writes what `change` makes of the state file as it is on the disk now.
fn update(store: &Path, change: impl FnOnce(&mut StateFile)) -> anyhow::Result<()> {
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
mod install;
mod opened;

pub(crate) use copies::{list as list_copies, CloudCopy};
pub(crate) use install::{install_into, InstallError};
pub(crate) use opened::{checkout_of, CopyError, EntryRestored, OpenedCopies, OpenedEntry};
mod history;
pub(super) mod schedule;

pub(super) use history::{look_for_conflict, pick, PickError};

#[cfg(test)]
mod tests;
