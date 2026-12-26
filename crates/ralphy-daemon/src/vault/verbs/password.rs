//! `vault.check` and `vault.password` (ADR-0092 D7): the answer to the password check, and
//! the password change of an open vault. Both need the vault open, and both keep it open.
//! A typed password also replaces the identity of the vault, once per vault (ADR-0109 D6).

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use age::pq;
use serde_json::{json, Value};

use super::super::capture::{self, BodyError};
use super::super::conflict;
use super::super::format;
use super::super::keystore::KeyStore;
use super::super::password;
use super::entries::body_refusal;
use super::open::{failed, read_vault, refusal, text};
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// Held by each verb that types a password, from its read of the vault file to the end: two at
/// once never keep an identity that the other one replaced.
static TYPED: Mutex<()> = Mutex::new(());

pub(super) fn typed() -> MutexGuard<'static, ()> {
    capture::lock(&TYPED)
}

/// Whether the payload's `password` opens the vault. A right answer starts the 14 days again
/// from `now` and replaces the identity of the vault; a wrong one changes nothing.
pub(super) fn check(
    checkout: &Path,
    keys: &KeyStore,
    payload: &Value,
    now: jiff::Timestamp,
) -> Reply {
    let password = text(payload, "password")?;
    let _one = typed();
    let (bytes, _) = open_vault(checkout, keys)?;
    let right = password::is_right(&bytes, password).map_err(|e| refusal(&e))?;
    if right {
        keys.checked(checkout, now)
            .map_err(|e| failed("keeping the time of the check", &e))?;
        replace_once(checkout, keys, password);
    }
    Ok(json!({ "status": "ok", "right": right }))
}

/// Locks the vault with the payload's `password`, which `confirm` repeats. The old password
/// is not asked: the vault gets a new identity, or the kept one re-encrypts itself. The write
/// holds the lock of every vault write, so a body written at the same time is kept.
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
    let _one = typed();
    if !replace_once(checkout, keys, new) {
        capture::rewrite(checkout, keys, |bytes, identity| {
            format::change_password(bytes, identity, new)
        })
        .map_err(|e| body_refusal(&e))?;
    }
    if let Err(e) = keys.checked(checkout, now) {
        tracing::warn!(error = %format!("{e:#}"), "could not keep the time of the password check");
    }
    Ok(json!({ "status": "ok", "state": "open" }))
}

/// Gives the open vault of `checkout` a new identity, locked by the `password` just typed, the
/// first time only (ADR-0109 D6); `true` when it did. After a failure the vault keeps an
/// identity that opens it, and the next typed password tries again.
pub(super) fn replace_once(checkout: &Path, keys: &KeyStore, password: &str) -> bool {
    let replaced = match may_replace(checkout, keys) {
        Ok(true) => capture::replace_identity(checkout, keys, password)
            .map_err(|e| anyhow::anyhow!("writing the vault: {e:?}")),
        other => other,
    };
    if let Ok(true) = replaced {
        // The other side of a merge conflict is sealed to the new identity, then the old one goes.
        conflict::opened(checkout, keys);
    }
    replaced.unwrap_or_else(|e| {
        tracing::warn!(error = format!("{e:#}"), "a vault keeps its identity");
        false
    })
}

/// Whether the vault of `checkout` is open and in no conflict, and its new identity would be
/// sealed. What a replacement that stopped left in the store is settled first.
fn may_replace(checkout: &Path, keys: &KeyStore) -> anyhow::Result<bool> {
    match capture::read_open(checkout, keys) {
        Ok(_) => conflict::opened(checkout, keys),
        Err(BodyError::Disk(e)) => return Err(e),
        Err(
            BodyError::Missing
            | BodyError::Closed
            | BodyError::Unreadable(_)
            | BodyError::Changed
            | BodyError::Gone,
        ) => return Ok(false),
    }
    let in_conflict = conflict::in_conflict(checkout)
        .map_err(|e| anyhow::anyhow!("reading whether the vault is in a merge conflict: {e:?}"))?;
    Ok(!in_conflict && keys.seals()?)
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
