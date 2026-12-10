//! The verbs of the CLI (ADR-0092 D10–D13): `vault.list` as a bearer sees it, `vault.show`,
//! `vault.env` and `vault.set`. Only the reply of `vault.env` holds hidden values, for the
//! command `ralphy vault run` starts; each `vault.env` and `vault.set` is written to the record
//! of uses. A log line names secrets and counts, never with a value (D14).

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::super::body::{Body, Field, FieldKind, Secret};
use super::super::capture;
use super::super::keystore::KeyStore;
use super::super::secrets::{self, FieldInput};
use super::super::uses::{self, Use, UseVerb};
use super::super::FILE_NAME;
use super::entries::body_refusal;
use super::open::failed;
use super::secrets::{field_view, secret_refusal, text};
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// The origin of a use when the CLI knows no console or run.
const TERMINAL: &str = "terminal";
/// The longest origin kept; the CLI sends an id.
const ORIGIN_LIMIT: usize = 200;
/// The most characters of a program kept in the record of uses.
const PROGRAM_LIMIT: usize = 256;
/// The most characters of the arguments of a program, together, kept in the record of uses.
const ARGS_LIMIT: usize = 1024;
/// What ends a program or an argument that was cut.
const CUT: char = '\u{2026}';

/// Refuses a checkout whose vault is not open here. The CLI never asks for the password: the
/// operator opens the vault in the ADE (D10).
pub(super) fn require_open(checkout: &Path, keys: &KeyStore) -> Result<(), Refusal> {
    if !checkout.join(FILE_NAME).is_file() {
        return Err(DaemonFailure::VaultMissing.failure(&[]));
    }
    let identity = keys
        .identity_path(checkout)
        .map_err(|e| failed("reading the key store", &e))?;
    if identity.is_file() {
        Ok(())
    } else {
        Err(DaemonFailure::VaultClosedForTheCli.failure(&[]))
    }
}

/// The entries and the secrets of the open vault: paths, states, names and variable names.
/// No value, not even of a text field: `vault.show` gives those.
pub(super) fn list(checkout: &Path, keys: &KeyStore) -> Reply {
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let entries: Vec<Value> = body
        .entries
        .iter()
        .map(|e| json!({ "path": e.path, "state": e.state }))
        .collect();
    let secrets: Vec<Value> = body.secrets.iter().map(secret_names).collect();
    Ok(json!({ "status": "ok", "entries": entries, "secrets": secrets }))
}

fn secret_names(secret: &Secret) -> Value {
    let fields: Vec<Value> = secret
        .fields
        .iter()
        .map(|f| {
            json!({
                "name": f.name,
                "kind": f.kind,
                "variable": variable_name(&secret.name, f),
                "set": !f.values.is_empty(),
            })
        })
        .collect();
    json!({ "name": secret.name, "fields": fields })
}

/// The payload's `secret`, with the values of its text fields only.
pub(super) fn show(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let name = text(payload, "secret")?;
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let secret = find(&body, name)?;
    Ok(json!({ "status": "ok", "secret": secret_view(secret) }))
}

/// The fields of the payload's `secrets` as variables, for the payload's `program`. The use is
/// recorded before the reply: a use that cannot be recorded gets no value (D13).
pub(super) fn env(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let names = secret_list(payload)?;
    let used = use_of(UseVerb::Run, names.join(", "), payload)?;
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let variables = variables(&body, &names)?;
    uses::record(keys, checkout, &used).map_err(|e| failed("writing the record of uses", &e))?;
    tracing::info!(
        secrets = names.len(),
        variables = variables.len(),
        "a command of the CLI got the variables of vault secrets"
    );
    Ok(json!({ "status": "ok", "env": variables }))
}

/// Sets the payload's `value` on the `field` of its `secret`. The field keeps its kind and its
/// variable name; `hidden: true` makes it hidden. A new field is hidden unless `hidden` is
/// `false`.
pub(super) fn set(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let name = text(payload, "secret")?;
    let field = text(payload, "field")?;
    let value = text(payload, "value")?;
    let hidden = payload.get("hidden").and_then(Value::as_bool);
    let used = use_of(UseVerb::Set, name.to_owned(), payload)?;
    let time = capture::now();
    let (body, saved) = capture::change(checkout, keys, |body| {
        let (kind, env) = kept_kind_and_variable(body, name, field, hidden);
        let input = FieldInput {
            name: field,
            kind,
            env: env.as_deref(),
            value: Some(value),
        };
        secrets::save(body, name, &[input], &time)
    })
    .map_err(|e| body_refusal(&e))?;
    let dropped = saved.map_err(|e| secret_refusal(&e))?;
    capture::add_dropped(checkout, dropped);
    uses::record(keys, checkout, &used).map_err(|e| failed("writing the record of uses", &e))?;
    tracing::info!(
        secret = name,
        field,
        "a field of a vault secret was set from the CLI"
    );
    let secret = find(&body, name)?;
    Ok(json!({ "status": "ok", "secret": secret_view(secret) }))
}

/// The kind and variable name a set keeps: the field's own, made hidden by `hidden: true`. A new
/// field has no variable name and is hidden unless `hidden` is `false`.
fn kept_kind_and_variable(
    body: &Body,
    secret: &str,
    field: &str,
    hidden: Option<bool>,
) -> (FieldKind, Option<String>) {
    let found = body
        .secrets
        .iter()
        .find(|s| s.name == secret)
        .and_then(|s| s.fields.iter().find(|f| f.name == field));
    let Some(found) = found else {
        let as_text = hidden == Some(false);
        return (
            if as_text {
                FieldKind::Text
            } else {
                FieldKind::Hidden
            },
            None,
        );
    };
    let kind = if hidden == Some(true) {
        FieldKind::Hidden
    } else {
        found.kind
    };
    (kind, found.env.clone())
}

fn find<'a>(body: &'a Body, name: &str) -> Result<&'a Secret, Refusal> {
    body.secrets
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| DaemonFailure::VaultNoSecret.failure(&[]))
}

fn secret_view(secret: &Secret) -> Value {
    let fields: Vec<Value> = secret
        .fields
        .iter()
        .map(|f| {
            let mut view = field_view(f);
            if let Some(map) = view.as_object_mut() {
                map.insert("variable".to_owned(), json!(variable_name(&secret.name, f)));
            }
            view
        })
        .collect();
    json!({ "name": secret.name, "fields": fields })
}

/// The variable a field is given as: its own name, else `<SECRET>_<FIELD>` in upper case with
/// every character that is not an ASCII letter or digit as `_` (D11).
fn variable_name(secret: &str, field: &Field) -> String {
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

/// One variable for each field with a value of the secrets `names`. Two fields with one name,
/// without regard to case as Windows reads them, fail before any value leaves (D11).
fn variables(body: &Body, names: &[String]) -> Result<Vec<Value>, Refusal> {
    let mut found: Vec<(String, String, &Field)> = Vec::new();
    for name in names {
        let secret = find(body, name)?;
        for field in secret.fields.iter().filter(|f| !f.values.is_empty()) {
            let variable = variable_name(&secret.name, field);
            let label = format!("{}.{}", secret.name, field.name);
            if let Some((_, first, _)) = found
                .iter()
                .find(|(v, ..)| v.eq_ignore_ascii_case(&variable))
            {
                let names = [("first", first.as_str()), ("second", label.as_str())];
                return Err(DaemonFailure::VaultSameVariable.failure(&names));
            }
            found.push((variable, label, field));
        }
    }
    Ok(found
        .into_iter()
        .map(|(v, _, f)| variable_view(&v, f))
        .collect())
}

fn variable_view(name: &str, field: &Field) -> Value {
    let value = field.values.last().map(|v| v.value.as_str());
    json!({ "name": name, "value": value, "hidden": field.kind == FieldKind::Hidden })
}

/// The payload's `secrets`: one name or more, each once.
fn secret_list(payload: &Value) -> Result<Vec<String>, Refusal> {
    let raw = payload.get("secrets").cloned().unwrap_or(Value::Null);
    let mut names = Vec::<String>::deserialize(raw)
        .map_err(|_not_a_list| DaemonFailure::VaultBadOptions.failure(&[]))?;
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|name| seen.insert(name.clone()));
    if names.is_empty() {
        return Err(DaemonFailure::VaultBadOptions.failure(&[]));
    }
    Ok(names)
}

/// The use the payload describes: the `program` and `args` the CLI runs, and its `origin`. A
/// `run` names its program.
fn use_of(verb: UseVerb, secret: String, payload: &Value) -> Result<Use, Refusal> {
    let bad = || DaemonFailure::VaultBadOptions.failure(&[]);
    let program = payload.get("program").and_then(Value::as_str).unwrap_or("");
    if verb == UseVerb::Run && program.is_empty() {
        return Err(bad());
    }
    let args = match payload.get("args") {
        None => Vec::new(),
        Some(args) => Vec::<String>::deserialize(args).map_err(|_not_a_list| bad())?,
    };
    let origin = payload
        .get("origin")
        .and_then(Value::as_str)
        .map(|o| {
            o.chars()
                .filter(|c| !c.is_control())
                .take(ORIGIN_LIMIT)
                .collect::<String>()
        })
        .filter(|o| !o.trim().is_empty())
        .unwrap_or_else(|| TERMINAL.to_owned());
    Ok(Use {
        verb,
        secret,
        program: cut(program, PROGRAM_LIMIT),
        args: cut_args(args),
        time: capture::now(),
        origin,
    })
}

/// `text`, or its first characters and the mark of a cut when it is longer than `limit`.
fn cut(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    cut_to(text, limit.saturating_sub(1))
}

/// The first `kept` characters of `text` and the mark of a cut.
fn cut_to(text: &str, kept: usize) -> String {
    let mut part: String = text.chars().take(kept).collect();
    part.push(CUT);
    part
}

/// The arguments whose characters together are at most `ARGS_LIMIT`. When they are more, the
/// argument that passes the limit ends with the mark of a cut, and the ones after it are left
/// out.
fn cut_args(args: Vec<String>) -> Vec<String> {
    let total: usize = args.iter().map(|a| a.chars().count()).sum();
    if total <= ARGS_LIMIT {
        return args;
    }
    let mut left = ARGS_LIMIT.saturating_sub(1);
    let mut kept = Vec::new();
    for arg in args {
        let size = arg.chars().count();
        if size > left {
            kept.push(cut_to(&arg, left));
            break;
        }
        left -= size;
        kept.push(arg);
    }
    kept
}
