//! `vault.sides`, `vault.pick`, `vault.other`, `vault.copy` and `vault.discard` (ADR-0092
//! D16): a merge conflict of the vault file picks one whole side, and the items only the other
//! side holds are copied in one at a time. A vault file that changed outside the daemon (D2c)
//! offers the sides `disk` and `saved` through the same two verbs. A reply names sides, paths,
//! names, counts, times and sizes, never content (D14).

use std::path::Path;

use serde_json::{json, Map, Value};

use super::super::body::Body;
use super::super::capture::{self, BodyError};
use super::super::changed::{self, KeptSide, SideView};
use super::super::conflict::{self, ConflictError, Item, Only, Picked, Side};
use super::super::keystore::KeyStore;
use super::entries::{body_refusal, entry_path, entry_refusal};
use super::open::{failed, refusal};
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// The two sides of a vault file that changed outside the daemon, else of the merge conflict
/// of the vault file, with the paths and names each one holds when an identity of this host
/// opens it.
pub(super) fn sides(checkout: &Path, keys: &KeyStore) -> Reply {
    let changed = changed::sides(checkout, keys).map_err(|e| body_refusal(&e))?;
    if let Some(views) = changed {
        return Ok(changed_sides(&views));
    }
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

/// The reply of `vault.sides` for a vault file that changed outside the daemon: the time of
/// each side, and its counts when the identity of the vault opens it.
fn changed_sides(views: &[SideView]) -> Value {
    let sides: Vec<Value> = views
        .iter()
        .map(|view| {
            let mut side = Map::new();
            side.insert("side".to_owned(), json!(view.side.name()));
            let modified = view.modified.map(|time| time.to_string());
            side.insert("modified".to_owned(), json!(modified));
            side.insert("opens".to_owned(), json!(view.counts.is_some()));
            if let Some(counts) = view.counts {
                side.insert("entries".to_owned(), json!(counts.entries));
                side.insert("secrets".to_owned(), json!(counts.secrets));
            }
            Value::Object(side)
        })
        .collect();
    json!({ "status": "ok", "conflict": true, "sides": sides })
}

/// Writes the payload's `side` to the vault file: `disk` or `saved` for a vault file that
/// changed outside the daemon, else `ours` or `theirs` of a merge conflict, keeping the other.
pub(super) fn pick(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let name = payload
        .get("side")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if let Some(side) = KeptSide::of(name) {
        return pick_kept(checkout, keys, side);
    }
    let side = Side::of(name).ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))?;
    match capture::read_checked(checkout, keys) {
        Err(e @ (BodyError::Changed | BodyError::Gone | BodyError::Disk(_))) => {
            return Err(body_refusal(&e));
        }
        Ok(_) | Err(BodyError::Missing | BodyError::Closed | BodyError::Unreadable(_)) => {}
    }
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

/// Keeps `side` of a vault file that changed outside the daemon, and replies the state after.
fn pick_kept(checkout: &Path, keys: &KeyStore, side: KeptSide) -> Reply {
    let picked = changed::pick(checkout, keys, side).map_err(|e| failed("picking a side", &e))?;
    if !picked {
        return Err(DaemonFailure::VaultMissing.failure(&[]));
    }
    let reply = super::open::state(checkout, keys)?;
    let state = reply.get("state").cloned().unwrap_or(Value::Null);
    Ok(json!({ "status": "ok", "picked": side.name(), "state": state }))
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
