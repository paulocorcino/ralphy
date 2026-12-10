//! `vault.state`, `vault.create`, `vault.open` and `vault.attributes`: a vault is made and
//! opened with a password, and its identity is kept in the key store (ADR-0092 D5, D6).
//! The vault file is written in the working tree only; no git command touches it (D2).

use std::io::Write;
use std::path::Path;

use anyhow::Context;

use serde_json::{json, Value};

use super::super::body::Body;
use super::super::format::{self, VaultError};
use super::super::keystore::KeyStore;
use super::super::FILE_NAME;
use super::entries::vault_warnings;
use super::Refusal;
use crate::DaemonFailure;

/// The `.gitattributes` line that keeps git from merging or diffing the vault as text.
const ATTRIBUTES_LINE: &[u8] = b".ralphy.vault binary";
/// The patterns a `.gitattributes` line may use for the vault file.
const VAULT_PATTERNS: &[&[u8]] = &[b".ralphy.vault", b"/.ralphy.vault", b"*.ralphy.vault"];

type Reply = Result<Value, Refusal>;

/// Whether the checkout has a vault, whether it is open, whether `.gitattributes` marks it
/// binary, and what git does wrong with it. An open vault lists the paths of its entries.
pub(super) fn state(checkout: &Path, keys: &KeyStore) -> Reply {
    let gitattributes = has_attributes_line(&read_attributes(checkout)?);
    let warnings = vault_warnings(checkout);
    let Some(bytes) = read_vault(checkout)? else {
        return Ok(json!({
            "status": "ok", "state": "none", "gitattributes": gitattributes, "warnings": warnings,
        }));
    };
    let Some(body) = open_body(checkout, keys, &bytes) else {
        return Ok(json!({
            "status": "ok", "state": "closed", "gitattributes": gitattributes,
            "warnings": warnings,
        }));
    };
    Ok(json!({
        "status": "ok", "state": "open", "gitattributes": gitattributes,
        "entries": entry_paths(&body), "warnings": warnings,
    }))
}

/// Makes the vault of the checkout with the payload's `password`, which `confirm` repeats.
/// The new vault is open.
pub(super) fn create(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let password = text(payload, "password")?;
    if password != text(payload, "confirm")? {
        return Err(DaemonFailure::VaultPasswordsDiffer.failure(&[]));
    }
    format::check_password(password).map_err(|e| refusal(&e))?;
    let path = checkout.join(FILE_NAME);
    if path.exists() {
        return Err(DaemonFailure::VaultExists.failure(&[]));
    }
    let created = format::create(password, &Body::default()).map_err(|e| refusal(&e))?;
    match write_new(&path, &created.bytes).map_err(|e| failed("writing the vault", &e))? {
        Written::New => {}
        Written::AlreadyThere => return Err(DaemonFailure::VaultExists.failure(&[])),
    }
    keys.keep(checkout, &created.identity)
        .map_err(|e| failed("keeping the vault identity", &e))?;
    Ok(json!({ "status": "ok", "state": "open" }))
}

/// Opens the vault of the checkout with the payload's `password` and keeps its identity.
pub(super) fn open(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let password = text(payload, "password")?;
    let bytes = read_vault(checkout)?.ok_or_else(|| DaemonFailure::VaultMissing.failure(&[]))?;
    let opened = format::open(&bytes, password).map_err(|e| refusal(&e))?;
    keys.keep(checkout, &opened.identity)
        .map_err(|e| failed("keeping the vault identity", &e))?;
    Ok(json!({ "status": "ok", "state": "open", "entries": entry_paths(&opened.body) }))
}

/// The paths of the entries of an open vault, which the ADE lists.
fn entry_paths(body: &Body) -> Vec<&str> {
    body.entries.iter().map(|e| e.path.as_str()).collect()
}

/// Adds the line that marks the vault file binary to `.gitattributes`, once. The line is
/// appended, so every other byte of the file, and a link the file is, stays as it was.
pub(super) fn attributes(checkout: &Path) -> Reply {
    let old = read_attributes(checkout)?;
    if !has_attributes_line(&old) {
        append_line(&checkout.join(".gitattributes"), &old, ATTRIBUTES_LINE)
            .map_err(|e| failed("writing .gitattributes", &e))?;
    }
    Ok(json!({ "status": "ok", "gitattributes": true }))
}

/// Appends `line` to the text file at `path`, whose bytes are `old`, with the file's own line
/// ending. Every other byte of the file, and a link the file is, stays as it was.
pub(super) fn append_line(path: &Path, old: &[u8], line: &[u8]) -> anyhow::Result<()> {
    let newline: &[u8] = if old.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let mut added = Vec::new();
    if !old.is_empty() && !old.ends_with(b"\n") {
        added.extend_from_slice(newline);
    }
    added.extend_from_slice(line);
    added.extend_from_slice(newline);
    append(path, &added)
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

fn read_attributes(checkout: &Path) -> Result<Vec<u8>, Refusal> {
    let bytes = read_optional(&checkout.join(".gitattributes"))
        .map_err(|e| failed("reading .gitattributes", &e))?;
    Ok(bytes.unwrap_or_default())
}

pub(in crate::vault) fn read_optional(path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context(format!("reading {}", path.display()))),
    }
}

/// Whether a line of `.gitattributes` marks the vault file binary.
fn has_attributes_line(text: &[u8]) -> bool {
    text.split(|&b| b == b'\n').any(|line| {
        let mut words = line
            .split(u8::is_ascii_whitespace)
            .filter(|w| !w.is_empty());
        words.next().is_some_and(|p| VAULT_PATTERNS.contains(&p)) && words.any(|a| a == b"binary")
    })
}

/// Appends `bytes` to `path`, and makes the file when it is absent.
fn append(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .with_context(|| format!("appending to {}", path.display()))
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

pub(super) fn write_synced(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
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
