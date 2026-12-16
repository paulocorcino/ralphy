//! What a peer gives its main daemon, which sends the peer's vaults to the cloud space while
//! the peer has no connection of its own (ADR-0103 and ADR-0072 D8, amendments 2026-12-14):
//! the list of its vault checkouts with their stamp, the encrypted bytes of one vault while its
//! vault space is on, and the record of the result of a send the main daemon made.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use ralphy_cloud_storage::{CloudStorage, StorageError};
use serde::{Deserialize, Serialize};

use super::super::capture::BodyError;
use super::super::keystore::KeyStore;
use super::super::FILE_NAME;
use super::state::{hash_of, read_states, record_failed, record_sent, SendState, Sent, VaultSpace};
use super::version::{send_bytes, without_credentials, Label};
use super::{
    file_vault_id, id_in, install, note_problem, problem_of, vault_with_id, Problem, SendError,
};
use crate::{checkout, registry};

/// The vault list of a peer, as its main daemon reads it.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct VaultList {
    /// The peer operator's switch: with it off, the peer gives no vault bytes.
    pub(crate) vault_space: bool,
    /// The peer sends by itself: its main daemon sends nothing for it.
    pub(crate) own_connection: bool,
    /// The host name a version of a vault of this peer is named after.
    pub(crate) host: String,
    /// The main daemon whose cloud claim on this peer holds; `None` when none holds.
    #[serde(default)]
    pub(crate) main: Option<String>,
    pub(crate) vaults: Vec<ListedVault>,
}

/// What the last send of a listed vault did; `none` before the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ListedState {
    None,
    Sent,
    Pending,
    Failed,
}

/// One vault checkout of a peer: where it is, its stamp, and what its last send did.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ListedVault {
    pub(crate) repo: String,
    /// The agent worktree; `None` for the project's own folder.
    pub(crate) checkout: Option<String>,
    /// The checkout's folder relative to the project's folder: empty for the project's own.
    pub(crate) rel: String,
    pub(crate) folder: String,
    pub(crate) remote: Option<String>,
    /// `None` for a version 1 vault, which has no vault id yet.
    pub(crate) vault_id: Option<String>,
    pub(crate) size: u64,
    /// The SHA-256 of the vault file, in lowercase hex: a new hash is a change.
    pub(crate) hash: String,
    pub(crate) state: ListedState,
    pub(crate) sent_at: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) last_version: Option<String>,
    pub(crate) sent_hash: Option<String>,
    /// RFC 3339: the first change that waits for a send; absent from an older peer.
    #[serde(default)]
    pub(crate) pending_since: Option<String>,
}

/// A checkout of a registered project.
pub(super) struct VaultCheckout {
    repo: String,
    checkout: Option<String>,
    rel: String,
    pub(super) root: PathBuf,
}

/// The vault list of the projects of the registry at `registry_path`, with the state file of
/// the daemon store `store`.
pub(crate) fn vault_list(
    registry_path: &Path,
    store: &Path,
    own_connection: bool,
    host: &str,
) -> anyhow::Result<VaultList> {
    let states = read_states(store);
    let vaults = vault_checkouts(registry_path)?
        .into_iter()
        .filter_map(|found| listed(found, &states.vaults))
        .collect();
    Ok(VaultList {
        vault_space: states.vault_space,
        own_connection,
        host: host.to_owned(),
        main: None,
        vaults,
    })
}

/// Every checkout of the registry that holds a vault: each project's folder, then its agent
/// worktrees.
pub(super) fn vault_checkouts(registry_path: &Path) -> anyhow::Result<Vec<VaultCheckout>> {
    let repos = registry::load_from(registry_path).context("reading the registry")?;
    let mut found = Vec::new();
    for (slug, entry) in &repos.repos {
        let primary = PathBuf::from(&entry.path);
        found.extend(worktrees(slug, &primary));
        found.push(VaultCheckout {
            repo: slug.clone(),
            checkout: None,
            rel: String::new(),
            root: primary,
        });
    }
    found.retain(|c| c.root.join(FILE_NAME).is_file());
    found.sort_by(|a, b| (&a.repo, &a.rel).cmp(&(&b.repo, &b.rel)));
    Ok(found)
}

/// The agent worktrees of the project `slug` whose folder is `primary`, confined under it.
fn worktrees(slug: &str, primary: &Path) -> Vec<VaultCheckout> {
    let Ok(entries) = std::fs::read_dir(primary.join(checkout::WORKTREES_REL)) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => found.extend(worktree(slug, primary, &entry.file_name())),
            Err(e) => tracing::debug!(error = %e, "a worktree folder could not be read"),
        }
    }
    found
}

fn worktree(slug: &str, primary: &Path, name: &std::ffi::OsStr) -> Option<VaultCheckout> {
    let name = name.to_str()?;
    let named = match checkout::resolve(name, |n| checkout::is_linked(primary, n)) {
        Ok(named) => named,
        Err(e) => {
            tracing::debug!(error = %e, "a worktree folder is not a linked worktree");
            return None;
        }
    };
    let confined = match named.confine(primary) {
        Ok(confined) => confined,
        Err(e) => {
            tracing::debug!(error = %e, "a worktree is not under its project");
            return None;
        }
    };
    Some(VaultCheckout {
        repo: slug.to_owned(),
        checkout: Some(name.to_owned()),
        rel: named.prefix(""),
        root: confined.root().to_path_buf(),
    })
}

/// The list row of the vault of `found`, or `None` when its file cannot be read.
fn listed(found: VaultCheckout, spaces: &BTreeMap<String, VaultSpace>) -> Option<ListedVault> {
    let path = found.root.join(FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::debug!(error = %e, "{} could not be read", path.display());
            return None;
        }
    };
    let vault_id = id_in(&bytes, path.display()).map(|id| id.to_string());
    let space = vault_id.as_ref().and_then(|id| spaces.get(id)).cloned();
    let folder = found
        .root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let remote = ralphy_git_read::origin_url(&found.root).map(|url| without_credentials(&url));
    Some(ListedVault {
        repo: found.repo,
        checkout: found.checkout,
        rel: found.rel,
        folder: folder.unwrap_or_default(),
        remote,
        vault_id,
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        hash: hash_of(&bytes),
        state: space
            .as_ref()
            .map_or(ListedState::None, |s| listed_state(s.state)),
        sent_at: space.as_ref().and_then(|s| s.sent_at.clone()),
        error: space.as_ref().and_then(|s| s.error.clone()),
        last_version: space.as_ref().and_then(|s| s.last_version.clone()),
        sent_hash: space.as_ref().and_then(|s| s.sent_hash.clone()),
        pending_since: space.and_then(|s| s.pending_since),
    })
}

fn listed_state(state: SendState) -> ListedState {
    match state {
        SendState::Sent => ListedState::Sent,
        SendState::Pending => ListedState::Pending,
        SendState::Failed => ListedState::Failed,
    }
}

/// The encrypted bytes of a vault, for its main daemon to send.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct VaultBytes {
    pub(crate) vault_id: String,
    pub(crate) hash: String,
    /// The vault file, in base64.
    pub(crate) bytes: String,
}

/// Why a peer gives no bytes of a vault to its main daemon.
#[derive(Debug)]
pub(crate) enum Withheld {
    /// The vault space is off, or the vault is excluded: the operator did not agree.
    NoConsent,
    /// This daemon sends its vaults by itself.
    OwnConnection,
    /// A version 1 vault that is closed gets its vault id only when it is open.
    NoVaultId,
    /// The checkout has no vault.
    NoVault,
    Disk(anyhow::Error),
}

/// The bytes of the vault of `checkout`, while the vault space of the daemon store `store` is
/// on, the vault is not excluded, and this daemon has no connection of its own.
pub(crate) fn bytes_for_main(
    checkout: &Path,
    store: &Path,
    own_connection: bool,
) -> Result<VaultBytes, Withheld> {
    let states = read_states(store);
    if !states.vault_space {
        return Err(Withheld::NoConsent);
    }
    if own_connection {
        return Err(Withheld::OwnConnection);
    }
    let (id, bytes) = vault_with_id(checkout, &KeyStore::in_store(store)).map_err(withheld)?;
    if states.excluded.contains(&id.to_string()) {
        return Err(Withheld::NoConsent);
    }
    Ok(VaultBytes {
        vault_id: id.to_string(),
        hash: hash_of(&bytes),
        bytes: data_encoding::BASE64.encode(&bytes),
    })
}

fn withheld(e: SendError) -> Withheld {
    match e {
        SendError::Body(BodyError::Missing | BodyError::Gone) => Withheld::NoVault,
        // A vault changed outside the daemon waits for the operator's pick, as a closed one
        // waits for its password: the main daemon is told that it cannot send it now.
        SendError::Body(BodyError::Closed | BodyError::Unreadable(_) | BodyError::Changed) => {
            Withheld::NoVaultId
        }
        SendError::Body(BodyError::Disk(e)) | SendError::Disk(e) => Withheld::Disk(e),
    }
}

/// What a send of the main daemon did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Outcome {
    Sent,
    Failed,
    QuotaFull,
}

/// The result of a send of the main daemon, for one vault of this peer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SendResult {
    pub(crate) vault_id: String,
    /// The SHA-256 of the bytes the main daemon sent, in lowercase hex.
    pub(crate) hash: String,
    pub(crate) outcome: Outcome,
    /// The version the send wrote; only for `sent`.
    #[serde(default)]
    pub(crate) version: Option<String>,
    /// RFC 3339: when the send ended.
    pub(crate) at: String,
    /// The reason of a failed send.
    #[serde(default)]
    pub(crate) error: Option<String>,
}

/// Why a result was not recorded.
#[derive(Debug)]
pub(crate) enum NotRecorded {
    /// The vault of the checkout does not have the result's vault id.
    OtherVault,
    /// The result is not one a send gives: a bad time, hash or version, or a failure with
    /// no reason.
    BadResult,
    Disk(anyhow::Error),
}

/// Records `result` for the vault of `checkout` in the daemon store `store`, as a send of this
/// daemon is recorded: the state file and the request of a failed send. Returns the recorded
/// state.
pub(crate) fn record_result(
    checkout: &Path,
    store: &Path,
    result: &SendResult,
) -> Result<ListedState, NotRecorded> {
    let id = file_vault_id(checkout)
        .filter(|id| id.to_string() == result.vault_id)
        .ok_or(NotRecorded::OtherVault)?;
    let at: jiff::Timestamp = result
        .at
        .parse()
        .map_err(|_not_a_time| NotRecorded::BadResult)?;
    if !is_sha256_hex(&result.hash) {
        return Err(NotRecorded::BadResult);
    }
    let failed = match result.outcome {
        Outcome::Sent => {
            let version = result
                .version
                .as_deref()
                .filter(|v| install::is_version_name(v))
                .ok_or(NotRecorded::BadResult)?;
            let sent = Sent {
                version,
                at,
                hash: &result.hash,
            };
            record_sent(store, checkout, id, &sent).map_err(NotRecorded::Disk)?;
            note_problem(id, checkout, None, at);
            return Ok(ListedState::Sent);
        }
        Outcome::Failed => (Problem::Failed, result.error.clone()),
        Outcome::QuotaFull => (
            Problem::QuotaFull,
            Some(
                result
                    .error
                    .clone()
                    .unwrap_or_else(|| StorageError::QuotaFull.to_string()),
            ),
        ),
    };
    let (problem, Some(error)) = failed else {
        return Err(NotRecorded::BadResult);
    };
    record_failed(store, id, error.clone()).map_err(NotRecorded::Disk)?;
    note_problem(id, checkout, Some((problem, error)), at);
    Ok(ListedState::Failed)
}

/// A vault of a peer, as its main daemon sends it: the peer's host and the vault's list row.
pub(crate) struct PeerVault<'a> {
    pub(crate) host: &'a str,
    pub(crate) listed: &'a ListedVault,
}

/// The bytes a peer gave are not a vault with the vault id it named: nothing is sent.
#[derive(Debug)]
pub(crate) struct NotTheVault;

/// Sends the bytes a peer gave as a new version of the cloud copy of its vault, named after
/// the peer's host, with the peer's last version as parent. It records nothing in this store
/// and notes no conflict. Returns the result to post back to the peer.
pub(crate) fn send_for_peer(
    storage: &dyn CloudStorage,
    vault: &PeerVault<'_>,
    given: &VaultBytes,
    now: jiff::Timestamp,
) -> Result<SendResult, NotTheVault> {
    let bytes = data_encoding::BASE64
        .decode(given.bytes.as_bytes())
        .map_err(|_not_base64| NotTheVault)?;
    let id = id_in(&bytes, "the bytes a peer gave")
        .filter(|id| id.to_string() == given.vault_id)
        .ok_or(NotTheVault)?;
    let listed = vault.listed;
    let label = Label::new(
        listed.folder.clone(),
        listed.remote.clone(),
        vault.host,
        now,
    );
    let sent = send_bytes(storage, id, &bytes, &label, listed.last_version.as_deref());
    let (outcome, version, error) = match sent {
        Ok(name) => (Outcome::Sent, Some(name), None),
        Err(e) => (outcome_of(&e), None, Some(e.to_string())),
    };
    Ok(SendResult {
        vault_id: given.vault_id.clone(),
        hash: hash_of(&bytes),
        outcome,
        version,
        at: now.to_string(),
        error,
    })
}

/// The outcome a failed send posts, as the request a local send would raise.
fn outcome_of(e: &StorageError) -> Outcome {
    match problem_of(e) {
        Problem::QuotaFull => Outcome::QuotaFull,
        Problem::Failed | Problem::Conflict | Problem::NoSender | Problem::OnlyHere => {
            Outcome::Failed
        }
    }
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests;
