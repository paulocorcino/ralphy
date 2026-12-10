//! `vault.check` and `vault.password` (ADR-0092 D7): the answer to the password check, and
//! the password change of an open vault. Both need the vault open, and both keep it open.

use std::path::Path;

use age::pq;
use serde_json::{json, Value};

use super::super::format;
use super::super::keystore::KeyStore;
use super::super::password;
use super::super::FILE_NAME;
use super::open::{failed, read_vault, refusal, text, write_synced};
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// Whether the payload's `password` opens the vault. A right answer starts the 14 days again
/// from `now`; a wrong one changes nothing.
pub(super) fn check(
    checkout: &Path,
    keys: &KeyStore,
    payload: &Value,
    now: jiff::Timestamp,
) -> Reply {
    let password = text(payload, "password")?;
    let (bytes, _) = open_vault(checkout, keys)?;
    let right = password::is_right(&bytes, password).map_err(|e| refusal(&e))?;
    if right {
        keys.checked(checkout, now)
            .map_err(|e| failed("keeping the time of the check", &e))?;
    }
    Ok(json!({ "status": "ok", "right": right }))
}

/// Locks the vault with the payload's `password`, which `confirm` repeats. The old password
/// is not asked: the kept identity re-encrypts itself, and the body stays as it is.
pub(super) fn change(
    checkout: &Path,
    keys: &KeyStore,
    payload: &Value,
    now: jiff::Timestamp,
) -> Reply {
    let new = text(payload, "password")?;
    if new != text(payload, "confirm")? {
        return Err(DaemonFailure::VaultPasswordsDiffer.failure(&[]));
    }
    format::check_password(new).map_err(|e| refusal(&e))?;
    let (bytes, identity) = open_vault(checkout, keys)?;
    let changed = format::change_password(&bytes, &identity, new).map_err(|e| refusal(&e))?;
    replace(&checkout.join(FILE_NAME), &changed).map_err(|e| failed("writing the vault", &e))?;
    if let Err(e) = keys.checked(checkout, now) {
        tracing::warn!(error = %format!("{e:#}"), "could not keep the time of the password check");
    }
    Ok(json!({ "status": "ok", "state": "open" }))
}

/// The vault file of the checkout and the identity the key store keeps for it.
fn open_vault(checkout: &Path, keys: &KeyStore) -> Result<(Vec<u8>, pq::Identity), Refusal> {
    let bytes = read_vault(checkout)?.ok_or_else(|| DaemonFailure::VaultMissing.failure(&[]))?;
    let identity = keys
        .identity(checkout)
        .map_err(|e| failed("reading the vault identity", &e))?
        .ok_or_else(|| DaemonFailure::VaultClosed.failure(&[]))?;
    Ok((bytes, identity))
}

/// Replaces the file at `path` with `bytes`: they go to a synced sibling temporary file that
/// is then renamed over `path`, so a reader sees the old file or the new one, never half.
fn replace(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let tmp = crate::owner_only::temp_sibling(path)?;
    let written = write_synced(&tmp, bytes).and_then(|()| {
        std::fs::rename(&tmp, path).map_err(|e| {
            anyhow::Error::new(e).context(format!(
                "renaming {} to {}",
                tmp.display(),
                path.display()
            ))
        })
    });
    if written.is_err() {
        if let Err(rm) = std::fs::remove_file(&tmp) {
            if rm.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(error = %rm, "could not remove {}", tmp.display());
            }
        }
    }
    written
}
