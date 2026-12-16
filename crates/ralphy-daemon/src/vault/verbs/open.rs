//! `vault.state`, `vault.create` and `vault.open`: a vault is made and opened with a password,
//! and its identity is kept in the key store (ADR-0092 D5, D6).
//! The vault file is written in the working tree only; no git command touches it, and the
//! exclude line keeps it out of git (D2).

use std::io::Write;
use std::path::Path;

use anyhow::Context;

use serde_json::{json, Map, Value};

use super::super::body::Body;
use super::super::capture::{self, BodyError};
use super::super::exclude;
use super::super::format::{self, VaultError};
use super::super::keystore::KeyStore;
use super::super::FILE_NAME;
use super::entries::body_refusal;
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// Whether the checkout has a vault, whether it is open or changed outside the daemon, and
/// whether git tracks it. An open vault lists the paths of its entries.
pub(super) fn state(checkout: &Path, keys: &KeyStore) -> Reply {
    let (state, entries) = match capture::read_checked(checkout, keys) {
        Ok(bytes) => match open_body(checkout, keys, &bytes) {
            Some(body) => ("open", Some(json!(entry_paths(&body)))),
            None => ("closed", None),
        },
        Err(BodyError::Missing) => ("none", None),
        Err(BodyError::Changed) => ("changed", None),
        Err(BodyError::Gone) => ("gone", None),
        Err(e @ (BodyError::Closed | BodyError::Unreadable(_) | BodyError::Disk(_))) => {
            return Err(body_refusal(&e));
        }
    };
    let mut reply = Map::new();
    reply.insert("status".to_owned(), json!("ok"));
    reply.insert("state".to_owned(), json!(state));
    reply.insert("warnings".to_owned(), json!([]));
    if let Some(entries) = entries {
        reply.insert("entries".to_owned(), entries);
    }
    if let Some(tracked) = tracked(checkout) {
        reply.insert("tracked".to_owned(), json!(tracked));
    }
    Ok(Value::Object(reply))
}

/// Whether git tracks the vault file of `checkout`; `None` when git could not say (D2d).
fn tracked(checkout: &Path) -> Option<bool> {
    match ralphy_git_read::is_tracked(checkout, Path::new(FILE_NAME)) {
        Ok(tracked) => Some(tracked),
        Err(e) => {
            tracing::debug!(
                error = format!("{e:#}"),
                "could not read whether git tracks the vault"
            );
            None
        }
    }
}

/// Makes the vault of the checkout with the payload's `password`, which `confirm` repeats.
/// The new vault is open. A vault file that went away outside the daemon is put back or let
/// go first (D2c).
pub(super) fn create(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let password = text(payload, "password")?;
    if password != text(payload, "confirm")? {
        return Err(DaemonFailure::VaultPasswordsDiffer.failure(&[]));
    }
    format::check_password(password).map_err(|e| refusal(&e))?;
    match capture::read_checked(checkout, keys) {
        Err(BodyError::Missing) => {}
        Err(e @ (BodyError::Gone | BodyError::Disk(_))) => return Err(body_refusal(&e)),
        Ok(_) | Err(BodyError::Changed | BodyError::Closed | BodyError::Unreadable(_)) => {
            return Err(DaemonFailure::VaultExists.failure(&[]))
        }
    }
    let created = format::create(password, &Body::default()).map_err(|e| refusal(&e))?;
    let written = capture::write_first(checkout, keys, &created.bytes)
        .map_err(|e| failed("writing the vault", &e))?;
    if written == Written::AlreadyThere {
        return Err(DaemonFailure::VaultExists.failure(&[]));
    }
    keys.keep(checkout, &created.identity)
        .map_err(|e| failed("keeping the vault identity", &e))?;
    exclude::keep_out_of_git(checkout);
    Ok(json!({ "status": "ok", "state": "open" }))
}

/// Opens the vault of the checkout with the payload's `password` and keeps its identity.
pub(super) fn open(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let password = text(payload, "password")?;
    let bytes = read_vault(checkout)?.ok_or_else(|| DaemonFailure::VaultMissing.failure(&[]))?;
    let opened = format::open(&bytes, password).map_err(|e| refusal(&e))?;
    keys.keep(checkout, &opened.identity)
        .map_err(|e| failed("keeping the vault identity", &e))?;
    exclude::keep_out_of_git(checkout);
    Ok(json!({ "status": "ok", "state": "open", "entries": entry_paths(&opened.body) }))
}

/// The paths of the entries of an open vault, which the ADE lists.
fn entry_paths(body: &Body) -> Vec<&str> {
    body.entries.iter().map(|e| e.path.as_str()).collect()
}

/// The body, when the key store opens the vault in `bytes`.
fn open_body(checkout: &Path, keys: &KeyStore, bytes: &[u8]) -> Option<Body> {
    let identity = match keys.identity(checkout) {
        Ok(identity) => identity?,
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the vault key store is unreadable"
            );
            return None;
        }
    };
    match format::read_body(bytes, &identity) {
        Ok(body) => Some(body),
        Err(e) => {
            tracing::warn!(error = %e, "the kept identity does not open the vault");
            None
        }
    }
}

pub(super) fn text<'a>(payload: &'a Value, key: &str) -> Result<&'a str, Refusal> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))
}

/// The refusal of a vault the format would not make or open.
pub(super) fn refusal(e: &VaultError) -> Refusal {
    match e {
        VaultError::PasswordTooShort => DaemonFailure::VaultPasswordTooShort.failure(&[]),
        VaultError::WrongPassword => DaemonFailure::VaultWrongPassword.failure(&[]),
        VaultError::NotAVault
        | VaultError::Damaged(_)
        | VaultError::Undecryptable { .. }
        | VaultError::BodyNotValid { .. }
        | VaultError::NewerBody(_)
        | VaultError::Encrypt(_) => {
            DaemonFailure::VaultUnreadable.failure(&[("cause", &e.to_string())])
        }
    }
}

/// The refusal of a step that failed on the disk; the error goes to the log.
pub(super) fn failed(what: &str, e: &anyhow::Error) -> Refusal {
    tracing::warn!(error = format!("{e:#}"), "{what} failed");
    DaemonFailure::VaultStepFailed.failure(&[("step", what)])
}

pub(super) fn read_vault(checkout: &Path) -> Result<Option<Vec<u8>>, Refusal> {
    read_optional(&checkout.join(FILE_NAME)).map_err(|e| failed("reading the vault", &e))
}

pub(in crate::vault) fn read_optional(path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context(format!("reading {}", path.display()))),
    }
}

/// What [`write_new`] found at its path.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::vault) enum Written {
    New,
    /// A file was already there; it is left as it was.
    AlreadyThere,
}

/// Writes `bytes` to `path` only when no file is there. The bytes go to a sibling temporary
/// file, are synced, and are then linked to `path`, which fails when a file is there: a
/// reader never sees half a file, and a file that appeared since a check is never replaced.
pub(in crate::vault) fn write_new(path: &Path, bytes: &[u8]) -> anyhow::Result<Written> {
    let tmp = crate::owner_only::temp_sibling(path)?;
    let written = write_synced(&tmp, bytes).and_then(|()| match std::fs::hard_link(&tmp, path) {
        Ok(()) => Ok(Written::New),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(Written::AlreadyThere),
        Err(e) => Err(anyhow::Error::new(e).context(format!(
            "linking {} to {}",
            tmp.display(),
            path.display()
        ))),
    });
    match std::fs::remove_file(&tmp) {
        Err(rm) if rm.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(error = %rm, "could not remove {}", tmp.display());
        }
        Ok(()) | Err(_) => {}
    }
    written
}

fn write_synced(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating {}", path.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests;
