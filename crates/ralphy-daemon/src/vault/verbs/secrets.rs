//! `vault.secrets`, `vault.reveal`, `vault.secret.save`, `vault.secret.remove` and
//! `vault.field.remove` (ADR-0092 D4, D14). A list carries names, kinds, variable names and the
//! values of text fields; a hidden value leaves the daemon only in the reply of `vault.reveal`.
//! A log line names a secret and counts fields, never with a value.

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::super::body::{Body, Field, FieldKind};
use super::super::capture;
use super::super::keystore::KeyStore;
use super::super::secrets::{self, FieldInput, SecretError};
use super::super::uses;
use super::entries::body_refusal;
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// One field of the payload of `vault.secret.save`.
#[derive(Deserialize)]
struct FieldPayload {
    name: String,
    kind: FieldKind,
    #[serde(default)]
    env: Option<String>,
    #[serde(default)]
    value: Option<String>,
}

impl FieldPayload {
    fn input(&self) -> FieldInput<'_> {
        FieldInput {
            name: &self.name,
            kind: self.kind,
            env: self.env.as_deref(),
            value: self.value.as_deref(),
        }
    }
}

/// The secrets of the open vault, with no hidden value, and the recent uses of the CLI (D13).
pub(super) fn list(checkout: &Path, keys: &KeyStore) -> Reply {
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let recent = uses::recent(keys, checkout).unwrap_or_else(|e| {
        tracing::warn!(
            error = format!("{e:#}"),
            "could not read the record of uses"
        );
        Vec::new()
    });
    let mut reply = listing(&body);
    if let Some(fields) = reply.as_object_mut() {
        fields.insert("uses".to_owned(), json!(recent));
    }
    Ok(reply)
}

/// The current value of the payload's `field` of its `secret`, for the operator to see or copy.
pub(super) fn reveal(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let secret = text(payload, "secret")?;
    let field = text(payload, "field")?;
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let value = secrets::reveal(&body, secret, field).map_err(|e| secret_refusal(&e))?;
    Ok(json!({ "status": "ok", "value": value }))
}

/// Saves the payload's `fields` into its `secret`, which is made when the vault has none, and
/// puts the secret in the payload's `profiles` when it has them. Only the operator sends it.
pub(super) fn save(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let secret = text(payload, "secret")?;
    let fields = field_payloads(payload)?;
    let profiles = profile_payload(payload)?;
    let inputs: Vec<FieldInput<'_>> = fields.iter().map(FieldPayload::input).collect();
    let time = capture::now();
    let (body, saved) = capture::change(checkout, keys, |body| {
        if let Some(profiles) = &profiles {
            secrets::check_profiles(profiles)?;
        }
        let dropped = secrets::save(body, secret, &inputs, &time)?;
        if let Some(profiles) = &profiles {
            secrets::set_profiles(body, secret, profiles);
        }
        Ok(dropped)
    })
    .map_err(|e| body_refusal(&e))?;
    let dropped = saved.map_err(|e| secret_refusal(&e))?;
    capture::add_dropped(checkout, dropped);
    tracing::info!(secret, fields = inputs.len(), "a vault secret was saved");
    Ok(listing(&body))
}

/// Takes the payload's `secret`, with the values of its fields, out of the vault.
pub(super) fn remove_secret(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let secret = text(payload, "secret")?;
    let (body, removed) =
        capture::change(checkout, keys, |body| secrets::remove_secret(body, secret))
            .map_err(|e| body_refusal(&e))?;
    removed.map_err(|e| secret_refusal(&e))?;
    tracing::info!(secret, "a vault secret was removed");
    Ok(listing(&body))
}

/// Takes the payload's `field`, with its values, out of its `secret`.
pub(super) fn remove_field(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let secret = text(payload, "secret")?;
    let field = text(payload, "field")?;
    let (body, removed) = capture::change(checkout, keys, |body| {
        secrets::remove_field(body, secret, field)
    })
    .map_err(|e| body_refusal(&e))?;
    removed.map_err(|e| secret_refusal(&e))?;
    tracing::info!(secret, field, "a field of a vault secret was removed");
    Ok(listing(&body))
}

/// The reply of a secret verb: every secret with its fields. A hidden field has no value.
fn listing(body: &Body) -> Value {
    let secrets: Vec<Value> = body
        .secrets
        .iter()
        .map(|s| {
            let fields: Vec<Value> = s.fields.iter().map(|f| field_view(&s.name, f)).collect();
            json!({ "name": s.name, "fields": fields, "profiles": s.profiles })
        })
        .collect();
    json!({ "status": "ok", "secrets": secrets })
}

/// A field as a reply shows it, with the variable a command gets it as.
pub(super) fn field_view(secret: &str, field: &Field) -> Value {
    let last = field.values.last();
    let value = match field.kind {
        FieldKind::Text => last.map(|v| v.value.as_str()),
        FieldKind::Hidden => None,
    };
    json!({
        "name": field.name,
        "kind": field.kind,
        "env": field.env,
        "variable": variable_name(secret, field),
        "set": last.is_some(),
        "time": last.map(|v| &v.time),
        "value": value,
    })
}

/// The variable a field is given as: its own name, else `<SECRET>_<FIELD>` in upper case with
/// every character that is not an ASCII letter or digit as `_` (D11).
pub(super) fn variable_name(secret: &str, field: &Field) -> String {
    if let Some(own) = field.env.as_deref().filter(|env| !env.is_empty()) {
        return own.to_owned();
    }
    format!("{secret}_{}", field.name)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}
pub(super) fn text<'a>(payload: &'a Value, key: &str) -> Result<&'a str, Refusal> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))
}

/// The payload's `fields`, absent for none. The serde error is not kept: it can quote a value.
fn field_payloads(payload: &Value) -> Result<Vec<FieldPayload>, Refusal> {
    let Some(fields) = payload.get("fields") else {
        return Ok(Vec::new());
    };
    Vec::<FieldPayload>::deserialize(fields)
        .map_err(|_may_quote_a_value| DaemonFailure::VaultBadOptions.failure(&[]))
}

/// The payload's `profiles`, absent to keep the secret's own.
fn profile_payload(payload: &Value) -> Result<Option<Vec<String>>, Refusal> {
    let Some(profiles) = payload.get("profiles") else {
        return Ok(None);
    };
    Vec::<String>::deserialize(profiles)
        .map(Some)
        .map_err(|_not_a_list| DaemonFailure::VaultBadOptions.failure(&[]))
}

pub(super) fn secret_refusal(e: &SecretError) -> Refusal {
    match e {
        SecretError::BadName => DaemonFailure::VaultBadName.failure(&[]),
        SecretError::FieldTwice => DaemonFailure::VaultBadOptions.failure(&[]),
        SecretError::BadVariable { field } => {
            DaemonFailure::VaultBadVariable.failure(&[("field", field)])
        }
        SecretError::SameVariable { first, second } => {
            DaemonFailure::VaultSameVariable.failure(&[("first", first), ("second", second)])
        }
        SecretError::VaultFull => DaemonFailure::VaultIsFull.failure(&[]),
        SecretError::NoSecret => DaemonFailure::VaultNoSecret.failure(&[]),
        SecretError::NoField => DaemonFailure::VaultNoField.failure(&[]),
        SecretError::LastField => DaemonFailure::VaultLastField.failure(&[]),
        SecretError::KindNeedsValue { field } => {
            DaemonFailure::VaultKindNeedsValue.failure(&[("field", field)])
        }
        SecretError::BadProfile { profile } => {
            DaemonFailure::VaultBadProfile.failure(&[("profile", profile)])
        }
    }
}
