//! `vault.state`, `vault.create`, `vault.open` and `vault.attributes`: a vault is made and
//! opened with a password, and its identity is kept in the key store (ADR-0092 D5, D6).
//! The vault file is written in the working tree only; no git command touches it (D2).

use std::path::Path;

use serde_json::{json, Value};

use super::super::body::Body;
use super::super::format::{self, VaultError};
use super::super::keystore::KeyStore;
use super::super::FILE_NAME;
use super::Refusal;
use crate::DaemonFailure;

/// The `.gitattributes` line that keeps git from merging or diffing the vault as text.
const ATTRIBUTES_LINE: &str = ".ralphy.vault binary";
/// The patterns a `.gitattributes` line may use for the vault file.
const VAULT_PATTERNS: &[&str] = &[".ralphy.vault", "/.ralphy.vault", "*.ralphy.vault"];

type Reply = Result<Value, Refusal>;

/// Whether the checkout has a vault, whether it is open, and whether `.gitattributes` marks
/// it binary. An open vault lists the paths of its entries.
pub(super) fn state(checkout: &Path, keys: &KeyStore) -> Reply {
    let gitattributes = has_attributes_line(&read_attributes(checkout)?);
    let Some(bytes) = read_vault(checkout)? else {
        return Ok(json!({ "status": "ok", "state": "none", "gitattributes": gitattributes }));
    };
    let Some(body) = open_body(checkout, keys, &bytes) else {
        return Ok(json!({ "status": "ok", "state": "closed", "gitattributes": gitattributes }));
    };
    Ok(json!({
        "status": "ok", "state": "open", "gitattributes": gitattributes,
        "entries": entry_paths(&body),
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
    write_replacing(&path, &created.bytes).map_err(|e| failed("writing the vault", &e))?;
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

/// Adds the line that marks the vault file binary to `.gitattributes`, once.
pub(super) fn attributes(checkout: &Path) -> Reply {
    let mut text = read_attributes(checkout)?;
    if !has_attributes_line(&text) {
        let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(newline);
        }
        text.push_str(ATTRIBUTES_LINE);
        text.push_str(newline);
        write_replacing(&checkout.join(".gitattributes"), text.as_bytes())
            .map_err(|e| failed("writing .gitattributes", &e))?;
    }
    Ok(json!({ "status": "ok", "gitattributes": true }))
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

fn text<'a>(payload: &'a Value, key: &str) -> Result<&'a str, Refusal> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))
}

/// The refusal of a vault the format would not make or open.
fn refusal(e: &VaultError) -> Refusal {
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
fn failed(what: &str, e: &anyhow::Error) -> Refusal {
    tracing::warn!(error = format!("{e:#}"), "{what} failed");
    DaemonFailure::VaultStepFailed.failure(&[("step", what)])
}

fn read_vault(checkout: &Path) -> Result<Option<Vec<u8>>, Refusal> {
    read_optional(&checkout.join(FILE_NAME)).map_err(|e| failed("reading the vault", &e))
}

fn read_attributes(checkout: &Path) -> Result<String, Refusal> {
    let bytes = read_optional(&checkout.join(".gitattributes"))
        .map_err(|e| failed("reading .gitattributes", &e))?;
    Ok(String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned())
}

fn read_optional(path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context(format!("reading {}", path.display()))),
    }
}

/// Whether a line of `.gitattributes` marks the vault file binary.
fn has_attributes_line(text: &str) -> bool {
    text.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.next().is_some_and(|p| VAULT_PATTERNS.contains(&p)) && words.any(|a| a == "binary")
    })
}

/// Writes `bytes` to a sibling temporary file, then renames it over `path`, so a reader never
/// sees half a file.
fn write_replacing(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use anyhow::Context;
    let mut name = path
        .file_name()
        .context("the path names no file")?
        .to_os_string();
    name.push(format!(".tmp-{}", std::process::id()));
    let tmp = path.with_file_name(name);
    let written = std::fs::write(&tmp, bytes)
        .with_context(|| format!("writing {}", tmp.display()))
        .and_then(|()| {
            std::fs::rename(&tmp, path)
                .with_context(|| format!("renaming {} to {}", tmp.display(), path.display()))
        });
    if written.is_err() {
        match std::fs::remove_file(&tmp) {
            Err(rm) if rm.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!(error = %rm, "could not remove {}", tmp.display());
            }
            Ok(()) | Err(_) => {}
        }
    }
    written
}
