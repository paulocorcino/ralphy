//! The verbs of the CLI (ADR-0092 D10–D13, D18): `vault.list` as a bearer sees it,
//! `vault.show`, `vault.env` and `vault.set`. Only the reply of `vault.env` holds hidden values,
//! for the command `ralphy vault run` or the shell `ralphy vault shell` starts; each `vault.env`
//! and `vault.set` is written to the record of uses. A log line names secrets and counts, never
//! with a value (D14).

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::super::body::{Body, Field, FieldKind, Secret};
use super::super::capture;
use super::super::keystore::KeyStore;
use super::super::secrets::{self, FieldInput, DEV_PROFILE};
use super::super::uses::{self, Use, UseVerb};
use super::super::FILE_NAME;
use super::entries::body_refusal;
use super::open::failed;
use super::secrets::{field_view, secret_refusal, text};
use super::Refusal;
use crate::{registry, DaemonFailure};

type Reply = Result<Value, Refusal>;

/// The origin of a use when the CLI knows no console or run.
const TERMINAL: &str = "terminal";
/// The longest origin kept; the CLI sends an id.
const ORIGIN_LIMIT: usize = 200;
/// The most characters of a folder of `--in` kept in the record of uses.
const FOLDER_LIMIT: usize = 1024;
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

/// The fields of the secrets the payload chooses as variables, for the payload's `program`.
/// The use is recorded before the reply: a use that cannot be recorded gets no value (D13).
/// With `dry_run`, the reply names each variable and its secret, with no value, and nothing is
/// recorded. With `shell`, the use is a shell, and the reply also names the repo of the vault,
/// found in `registry_path`, and the profile, for `RALPHY_VAULT` (D18).
pub(super) fn env(
    checkout: &Path,
    keys: &KeyStore,
    payload: &Value,
    registry_path: Option<&Path>,
) -> Reply {
    let choice = Choice::of(payload)?;
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    let chosen = choice.secrets(&body)?;
    let variables = variables(&chosen)?;
    if choice.dry_run {
        let named: Vec<Value> = variables.iter().map(Variable::source_view).collect();
        return Ok(json!({ "status": "ok", "env": named }));
    }
    let names: Vec<&str> = chosen.iter().map(|s| s.name.as_str()).collect();
    let verb = if choice.shell {
        UseVerb::Shell
    } else {
        UseVerb::Run
    };
    let used = use_of(verb, names.join(", "), choice.profile.clone(), payload)?;
    uses::record(keys, checkout, &used).map_err(|e| failed("writing the record of uses", &e))?;
    tracing::info!(
        secrets = names.len(),
        variables = variables.len(),
        "a command of the CLI got the variables of vault secrets"
    );
    let values: Vec<Value> = variables.iter().map(Variable::value_view).collect();
    if !choice.shell {
        return Ok(json!({ "status": "ok", "env": values }));
    }
    let repo = registry_path.and_then(|path| repo_key(path, checkout));
    Ok(json!({ "status": "ok", "env": values, "repo": repo, "profile": choice.profile }))
}

/// The registry key of `checkout`, an `owner/repo` key before a `path-<hash>` one.
fn repo_key(registry_path: &Path, checkout: &Path) -> Option<String> {
    let store = registry::load_from(registry_path)
        .inspect_err(|e| tracing::warn!(error = format!("{e:#}"), "the registry did not read"))
        .ok()?;
    let mut keys = store.slugs_for_path(checkout);
    keys.sort_by_key(|key| registry::is_hash_key(key));
    keys.into_iter().next()
}

/// The secrets a command of the CLI asks for (D11, D17): the secrets of `profile` and the
/// `named` ones. No profile and no name means the profile `dev`.
struct Choice {
    profile: Option<String>,
    named: Vec<String>,
    dry_run: bool,
    shell: bool,
}

impl Choice {
    fn of(payload: &Value) -> Result<Choice, Refusal> {
        let named = secret_list(payload)?;
        let profile = match payload.get("profile") {
            None | Some(Value::Null) => None,
            Some(Value::String(profile)) if secrets::is_profile(profile) => Some(profile.clone()),
            Some(Value::String(profile)) => {
                return Err(DaemonFailure::VaultBadProfile.failure(&[("profile", profile)]))
            }
            Some(_) => return Err(DaemonFailure::VaultBadOptions.failure(&[])),
        };
        let profile = profile.or_else(|| named.is_empty().then(|| DEV_PROFILE.to_owned()));
        let flag = |key: &str| payload.get(key).and_then(Value::as_bool) == Some(true);
        Ok(Choice {
            profile,
            named,
            dry_run: flag("dry_run"),
            shell: flag("shell"),
        })
    }

    /// The secrets of the profile in the order of the vault, then each named one not among
    /// them. A named secret the vault does not have fails.
    fn secrets<'a>(&self, body: &'a Body) -> Result<Vec<&'a Secret>, Refusal> {
        let mut chosen: Vec<&Secret> = match &self.profile {
            Some(profile) => body
                .secrets
                .iter()
                .filter(|s| s.profiles.contains(profile))
                .collect(),
            None => Vec::new(),
        };
        for name in &self.named {
            let secret = find(body, name)?;
            if !chosen.iter().any(|s| s.name == secret.name) {
                chosen.push(secret);
            }
        }
        Ok(chosen)
    }
}

/// Sets the payload's `value` on the `field` of its `secret`. The field keeps its kind and its
/// variable name; `hidden: true` makes it hidden. A new field is hidden unless `hidden` is
/// `false`.
pub(super) fn set(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let name = text(payload, "secret")?;
    let field = text(payload, "field")?;
    let value = text(payload, "value")?;
    let hidden = payload.get("hidden").and_then(Value::as_bool);
    let used = use_of(UseVerb::Set, name.to_owned(), None, payload)?;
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

/// One variable a command gets: its name, the secret and the field it comes from.
struct Variable<'a> {
    name: String,
    secret: &'a Secret,
    field: &'a Field,
}

impl Variable<'_> {
    fn value_view(&self) -> Value {
        let value = self.field.values.last().map(|v| v.value.as_str());
        let hidden = self.field.kind == FieldKind::Hidden;
        json!({ "name": self.name, "value": value, "hidden": hidden })
    }

    /// The variable for `--dry-run`: its name and its secret, never its value.
    fn source_view(&self) -> Value {
        json!({ "name": self.name, "secret": self.secret.name })
    }
}

/// One variable for each field with a value of the `chosen` secrets. Two fields with one name,
/// without regard to case as Windows reads them, fail before any value leaves (D11).
fn variables<'a>(chosen: &[&'a Secret]) -> Result<Vec<Variable<'a>>, Refusal> {
    let mut found: Vec<Variable<'a>> = Vec::new();
    for &secret in chosen {
        for field in secret.fields.iter().filter(|f| !f.values.is_empty()) {
            let name = variable_name(&secret.name, field);
            if let Some(first) = found.iter().find(|v| v.name.eq_ignore_ascii_case(&name)) {
                let first = format!("{}.{}", first.secret.name, first.field.name);
                let second = format!("{}.{}", secret.name, field.name);
                let names = [("first", first.as_str()), ("second", second.as_str())];
                return Err(DaemonFailure::VaultSameVariable.failure(&names));
            }
            found.push(Variable {
                name,
                secret,
                field,
            });
        }
    }
    Ok(found)
}

/// The payload's `secrets`, each once; none when it has none.
fn secret_list(payload: &Value) -> Result<Vec<String>, Refusal> {
    let raw = match payload.get("secrets") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(raw) => raw,
    };
    let mut names = Vec::<String>::deserialize(raw)
        .map_err(|_not_a_list| DaemonFailure::VaultBadOptions.failure(&[]))?;
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|name| seen.insert(name.clone()));
    Ok(names)
}

/// The use the payload describes: the `program` and `args` the CLI runs, its `origin`, and the
/// folders of `--in`. A `run` and a `shell` name their program.
fn use_of(
    verb: UseVerb,
    secret: String,
    profile: Option<String>,
    payload: &Value,
) -> Result<Use, Refusal> {
    let bad = || DaemonFailure::VaultBadOptions.failure(&[]);
    let program = payload.get("program").and_then(Value::as_str).unwrap_or("");
    if verb != UseVerb::Set && program.is_empty() {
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
    let in_folder = kept_folder(payload, "in", FOLDER_LIMIT);
    let cwd = in_folder
        .as_ref()
        .and_then(|_| kept_folder(payload, "cwd", FOLDER_LIMIT));
    Ok(Use {
        verb,
        secret,
        program: cut(program, PROGRAM_LIMIT),
        args: cut_args(args),
        time: capture::now(),
        origin,
        profile,
        in_folder,
        cwd,
    })
}

/// The payload's folder `key` with no control character, cut at `limit`; `None` when blank.
fn kept_folder(payload: &Value, key: &str, limit: usize) -> Option<String> {
    let text = payload.get(key).and_then(Value::as_str)?;
    let kept: String = text.chars().filter(|c| !c.is_control()).collect();
    (!kept.trim().is_empty()).then(|| cut(&kept, limit))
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
