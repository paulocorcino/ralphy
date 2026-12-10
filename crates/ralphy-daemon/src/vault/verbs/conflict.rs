//! `vault.sides`, `vault.pick`, `vault.other`, `vault.copy` and `vault.discard` (ADR-0092
//! D16): a merge conflict of the vault file picks one whole side, and the items only the other
//! side holds are copied in one at a time. A reply names sides, paths, names and sizes, never
//! content (D14).

use std::path::Path;

use serde_json::{json, Value};

use super::super::body::Body;
use super::super::conflict::{self, ConflictError, Item, Only, Picked, Side};
use super::super::keystore::KeyStore;
use super::entries::{body_refusal, entry_path, entry_refusal};
use super::open::{failed, refusal};
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// The two sides of the merge conflict of the vault file, with the paths and names each one
/// holds when an identity of this host opens it.
pub(super) fn sides(checkout: &Path, keys: &KeyStore) -> Reply {
    let views = conflict::sides(checkout, keys).map_err(|e| conflict_refusal(&e))?;
    let Some(views) = views else {
        return Ok(json!({ "status": "ok", "conflict": false, "sides": [] }));
    };
    let sides: Vec<Value> = views
        .iter()
        .map(|view| {
            let body = view.body.as_ref();
            json!({
                "side": view.side.name(),
                "opens": body.is_some(),
                "entries": body.map_or_default(entry_paths),
                "secrets": body.map_or_default(secret_names),
            })
        })
        .collect();
    Ok(json!({ "status": "ok", "conflict": true, "sides": sides }))
}

/// Writes the payload's `side` (`ours` or `theirs`) to the vault file and keeps the other.
pub(super) fn pick(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let side = payload
        .get("side")
        .and_then(Value::as_str)
        .and_then(Side::of);
    let side = side.ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))?;
    let picked = conflict::pick(checkout, keys, side).map_err(|e| conflict_refusal(&e))?;
    let (state, recaptured) = match picked {
        Picked::Open { recaptured } => ("open", recaptured),
        Picked::Closed => ("closed", 0),
    };
    tracing::info!(
        side = side.name(),
        state,
        recaptured,
        "a side of a vault merge conflict was picked"
    );
    Ok(json!({
        "status": "ok", "picked": side.name(), "state": state, "recaptured": recaptured,
    }))
}

/// What only the kept other side holds.
pub(super) fn other(checkout: &Path, keys: &KeyStore) -> Reply {
    let only = conflict::other(checkout, keys).map_err(|e| conflict_refusal(&e))?;
    Ok(other_reply(only.as_ref()))
}

/// Copies the payload's `secret`, or the entry at its `path`, from the other side into the
/// vault, and replies what only the other side still holds.
pub(super) fn copy(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let item = match payload.get("secret").and_then(Value::as_str) {
        Some(name) => Item::Secret(name.to_owned()),
        None => Item::Entry(entry_path(payload)?),
    };
    conflict::copy(checkout, keys, &item).map_err(|e| conflict_refusal(&e))?;
    tracing::info!("an item of the other side of a merge was copied into the vault");
    other(checkout, keys)
}

/// Deletes the kept other side.
pub(super) fn discard(checkout: &Path, keys: &KeyStore) -> Reply {
    let discarded = conflict::discard(checkout, keys).map_err(|e| conflict_refusal(&e))?;
    Ok(json!({ "status": "ok", "discarded": discarded }))
}

fn other_reply(only: Option<&Only>) -> Value {
    let Some(only) = only else {
        return json!({
            "status": "ok", "other": false, "opens": false, "entries": [], "secrets": [],
        });
    };
    let entries: Vec<Value> = only
        .entries
        .iter()
        .map(|e| json!({ "path": e.path, "size": e.versions.last().map(|v| v.size) }))
        .collect();
    let secrets: Vec<Value> = only
        .secrets
        .iter()
        .map(|s| json!({ "name": s.name }))
        .collect();
    json!({
        "status": "ok", "other": true, "opens": only.opens, "entries": entries,
        "secrets": secrets,
    })
}

fn entry_paths(body: &Body) -> Vec<String> {
    body.entries.iter().map(|e| e.path.clone()).collect()
}

fn secret_names(body: &Body) -> Vec<String> {
    body.secrets.iter().map(|s| s.name.clone()).collect()
}

fn conflict_refusal(e: &ConflictError) -> Refusal {
    match e {
        ConflictError::NotInConflict => DaemonFailure::VaultNotInConflict.failure(&[]),
        ConflictError::NotAVault => refusal(&super::super::format::VaultError::NotAVault),
        ConflictError::OtherSideKept => DaemonFailure::VaultOtherSideKept.failure(&[]),
        ConflictError::NoOtherSide => DaemonFailure::VaultNoOtherSide.failure(&[]),
        ConflictError::NotOnlyOnOtherSide => DaemonFailure::VaultNotOnOtherSide.failure(&[]),
        ConflictError::Git(e) => failed("reading the merge conflict from git", e),
        ConflictError::Disk(e) => failed("keeping the sides of the merge conflict", e),
        ConflictError::Body(e) => body_refusal(e),
        ConflictError::Entry(e) => entry_refusal(*e),
    }
}
