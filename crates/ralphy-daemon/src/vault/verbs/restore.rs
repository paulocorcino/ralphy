//! `vault.read` and `vault.restore` (ADR-0092 D10, D15): an entry's versions, the content of
//! one for the operator, and a restore that writes only after the confirmations. A text
//! version is sent as its text, a binary one as its size, hash and dates with its bytes in
//! base64 for a download. No log line carries content (D14).

use std::path::Path;

use serde_json::{json, Map, Value};

use super::super::body::{Anchor, Entry, Version};
use super::super::capture;
use super::super::keystore::KeyStore;
use super::super::restore::{self, Confirmed, Existing, RestoreError, Restored};
use super::entries::{body_refusal, checkout_path, entry_path};
use super::open::failed;
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// The versions of the entry at the payload's `path`, and the content of the one whose hash
/// is the payload's `hash`, or of the current one.
pub(super) fn read(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let path = entry_path(payload)?;
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let entry = find(&body.entries, &path)?;
    let version = pick(entry, payload)?;
    let versions: Vec<Value> = entry
        .versions
        .iter()
        .map(|v| json!({ "hash": v.hash, "time": v.time, "size": v.size }))
        .collect();
    let mut reply = Map::new();
    reply.insert("status".into(), json!("ok"));
    reply.insert("path".into(), json!(entry.path));
    reply.insert("executable".into(), json!(entry.executable));
    reply.insert("versions".into(), json!(versions));
    reply.insert("hash".into(), json!(version.hash));
    reply.insert("time".into(), json!(version.time));
    reply.insert("size".into(), json!(version.size));
    let (kind, key, content) = match as_text(&version.content) {
        Some(text) => ("text", "text", text.to_owned()),
        None => (
            "binary",
            "base64",
            data_encoding::BASE64.encode(&version.content),
        ),
    };
    reply.insert("kind".into(), json!(kind));
    reply.insert(key.into(), json!(content));
    Ok(Value::Object(reply))
}

/// Writes the version whose hash is the payload's `hash`, or the current one, to the
/// payload's `target`, or to the entry's own path. It writes only with `confirm: true`, and
/// over a file only with `overwrite: true` too; without them the reply asks for them.
pub(super) fn restore(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let path = entry_path(payload)?;
    let target = target(payload)?;
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let entry = find(&body.entries, &path)?;
    let version = pick(entry, payload)?;
    let said = Confirmed {
        restore: said_yes(payload, "confirm"),
        overwrite: said_yes(payload, "overwrite"),
    };
    let content = (version.content.as_slice(), entry.executable);
    let restored = match (&target, entry.anchor) {
        (Some(target), _) => restore::restore(checkout, target, content, said),
        (None, Anchor::Checkout) => restore::restore(checkout, &entry.path, content, said),
        (None, Anchor::Absolute) => {
            restore::restore_outside((keys, checkout), &entry.path, content, said)
        }
    };
    let target = target.unwrap_or_else(|| entry.path.clone());
    match restored.map_err(restore_refusal)? {
        Restored::AskFirst => Ok(json!({
            "status": "ok", "restored": false, "ask": "confirm", "target": target,
        })),
        Restored::AskOverwrite(existing) => Ok(json!({
            "status": "ok", "restored": false, "ask": "overwrite", "target": target,
            "difference": difference(&existing, version),
        })),
        Restored::Written => {
            tracing::info!(
                path,
                target,
                size = version.size,
                "a vault entry was restored"
            );
            Ok(json!({ "status": "ok", "restored": true, "target": target }))
        }
    }
}

fn find<'a>(entries: &'a [Entry], path: &str) -> Result<&'a Entry, Refusal> {
    entries
        .iter()
        .find(|e| e.path == path)
        .ok_or_else(|| DaemonFailure::VaultNoEntry.failure(&[]))
}

/// The version of `entry` whose hash is the payload's `hash`, or the current one.
fn pick<'a>(entry: &'a Entry, payload: &Value) -> Result<&'a Version, Refusal> {
    let version = match payload.get("hash") {
        None => entry.versions.last(),
        Some(Value::String(hash)) => entry.versions.iter().rfind(|v| v.hash == *hash),
        Some(_) => return Err(DaemonFailure::VaultBadOptions.failure(&[])),
    };
    version.ok_or_else(|| DaemonFailure::VaultNoVersion.failure(&[]))
}

/// The payload's `target`, by the rule of a checkout path, or `None` for the entry's own path.
fn target(payload: &Value) -> Result<Option<String>, Refusal> {
    match payload.get("target") {
        None => Ok(None),
        Some(Value::String(raw)) => checkout_path(raw)
            .map(Some)
            .ok_or_else(|| DaemonFailure::VaultBadTarget.failure(&[])),
        Some(_) => Err(DaemonFailure::VaultBadOptions.failure(&[])),
    }
}

/// Whether the payload's `key` is `true`; any other value is no.
fn said_yes(payload: &Value, key: &str) -> bool {
    payload.get(key).and_then(Value::as_bool) == Some(true)
}

/// The content as text, when it is UTF-8 with no NUL byte.
fn as_text(content: &[u8]) -> Option<&str> {
    std::str::from_utf8(content)
        .ok()
        .filter(|text| !text.contains('\0'))
}

/// What the operator compares before an overwrite: both texts, or both sizes and hashes.
fn difference(file: &Existing, version: &Version) -> Value {
    let now = file
        .is_whole()
        .then_some(file.content.as_slice())
        .and_then(as_text);
    match (now, as_text(&version.content)) {
        (Some(now), Some(then)) => json!({ "kind": "text", "file": now, "version": then }),
        _ => json!({
            "kind": "binary",
            "file": { "size": file.size, "hash": file.hash() },
            "version": { "size": version.size, "hash": version.hash },
        }),
    }
}

fn restore_refusal(e: RestoreError) -> Refusal {
    match e {
        RestoreError::BadTarget => DaemonFailure::VaultBadTarget.failure(&[]),
        RestoreError::Confined(e) => {
            tracing::debug!(error = %e, "a restore target does not resolve inside the checkout");
            DaemonFailure::VaultBadTarget.failure(&[])
        }
        RestoreError::Disk(e) => failed("restoring the file", &e),
    }
}
