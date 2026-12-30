//! The argv of the host verbs (ADR-0036 amendment 2026-09-29). Unlike every
//! other verb they carry free text (a destination, a key path, a name), so
//! each value is checked here before `ssh` can read it as an option.

use std::path::Path;

use zeroize::Zeroizing;

use super::{ArgvError, Verb};

impl Verb {
    /// The host family: no repo, local only, composed by [`host_argv`].
    pub fn is_host(self) -> bool {
        matches!(
            self,
            Verb::HostAliases
                | Verb::HostKey
                | Verb::HostTrust
                | Verb::HostCheck
                | Verb::HostAdd
                | Verb::HostInstall
                | Verb::HostRemove
                | Verb::HostUpdate
                | Verb::HostUpdateStop
        )
    }
}

/// The host flow that only the daemon starts. It is no [`Verb`], and `--continue` keeps it
/// from starting another replacement when the last one ended just before.
pub const REPLACE_KEY_ARGV: [&str; 3] = ["host", "replace-key", "--continue"];

/// The host flow that reads the new access token of the peer `id`. It is no [`Verb`]
/// either: only a refused token starts it.
pub fn refresh_token_argv(id: &str) -> [&str; 5] {
    ["host", "refresh-token", "--json", "--", id]
}

/// A destination or host name: an SSH config alias, `user@host` or
/// `ssh://user@host:port`, or a daemon id.
fn destination<'a>(
    payload: &'a serde_json::Value,
    key: &'static str,
) -> Result<&'a str, ArgvError> {
    let value = payload
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or(ArgvError::BadParam(key))?;
    let ok = (1..=255).contains(&value.chars().count())
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(value).ok_or(ArgvError::BadParam(key))
}

/// An optional string field: absent, `null` and `""` all mean "not given".
fn optional<'a>(
    payload: &'a serde_json::Value,
    key: &'static str,
) -> Result<Option<&'a str>, ArgvError> {
    match payload.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => match v.as_str() {
            Some("") => Ok(None),
            Some(s) => Ok(Some(s)),
            None => Err(ArgvError::BadParam(key)),
        },
    }
}

fn identity(payload: &serde_json::Value) -> Result<Option<&str>, ArgvError> {
    let Some(path) = optional(payload, "identity")? else {
        return Ok(None);
    };
    let ok =
        path.len() <= 4096 && !path.chars().any(char::is_control) && Path::new(path).is_absolute();
    ok.then_some(Some(path))
        .ok_or(ArgvError::BadParam("identity"))
}

/// The CLI's `validate_name` stays the authority; this only keeps the value a
/// single, non-option argument.
fn name(payload: &serde_json::Value) -> Result<Option<&str>, ArgvError> {
    let Some(name) = optional(payload, "name")? else {
        return Ok(None);
    };
    let ok = name.chars().count() <= 64
        && !name.starts_with('-')
        && !name.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(Some(name)).ok_or(ArgvError::BadParam("name"))
}

/// `SHA256:` and the 43 characters of an unpadded base64 SHA-256.
fn fingerprint(payload: &serde_json::Value) -> Result<&str, ArgvError> {
    let fp = payload
        .get("fingerprint")
        .and_then(|v| v.as_str())
        .ok_or(ArgvError::BadParam("fingerprint"))?;
    let ok = fp.strip_prefix("SHA256:").is_some_and(|b64| {
        b64.len() == 43
            && b64
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
    });
    ok.then_some(fp).ok_or(ArgvError::BadParam("fingerprint"))
}

/// An optional yes or no: absent and `null` mean no.
fn flag(payload: &serde_json::Value, key: &'static str) -> Result<bool, ArgvError> {
    match payload.get(key) {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or(ArgvError::BadParam(key)),
    }
}

/// The operator agreed in the ADE that the restart closes the consoles of the host.
const CLOSE_CONSOLES: &str = "close_consoles";

/// The longest password a host verb accepts.
const MAX_PASSWORD: usize = 1024;

/// The operator's password for a host verb that signs in, when the payload has
/// a non-empty one. It never goes into the argv: [`host_argv`] only adds
/// `--password-stdin`, and the caller writes it to the child's standard input.
pub fn host_password(
    verb: Verb,
    payload: &serde_json::Value,
) -> Result<Option<Zeroizing<String>>, ArgvError> {
    let Some(value) = payload.get("password") else {
        return Ok(None);
    };
    if !matches!(verb, Verb::HostCheck | Verb::HostAdd | Verb::HostInstall) {
        return Err(ArgvError::BadParam("password"));
    }
    let text = value.as_str().ok_or(ArgvError::BadParam("password"))?;
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() > MAX_PASSWORD || text.contains('\0') {
        return Err(ArgvError::BadParam("password"));
    }
    Ok(Some(Zeroizing::new(text.to_owned())))
}

/// Compose `ralphy host …` for a host verb. Any other verb, or any value
/// that fails its check, yields [`ArgvError`] and no argv.
pub fn host_argv(verb: Verb, payload: &serde_json::Value) -> Result<Vec<String>, ArgvError> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "a verb this builder does not serve is refused, which fails closed"
    )]
    let parts = match verb {
        Verb::HostAliases => vec!["aliases"],
        Verb::HostKey => vec!["key", destination(payload, "destination")?],
        Verb::HostTrust => vec![
            "trust",
            destination(payload, "destination")?,
            "--fingerprint",
            fingerprint(payload)?,
        ],
        Verb::HostCheck => sign_in_argv("check", verb, payload, true)?,
        Verb::HostAdd => sign_in_argv("add", verb, payload, true)?,
        // The dialog sends its whole payload; a name belongs to `add` only.
        Verb::HostInstall => sign_in_argv("install", verb, payload, false)?,
        Verb::HostRemove => remove_argv(payload)?,
        _ => return Err(ArgvError::BadParam("verb")),
    };
    Ok(std::iter::once("host")
        .chain(parts)
        .map(str::to_owned)
        .collect())
}

/// The words after `host` for a verb that signs in to the destination:
/// the destination, then the key, the name when the verb takes one, and the
/// flag that says the password comes on standard input.
fn sign_in_argv<'a>(
    sub: &'static str,
    verb: Verb,
    payload: &'a serde_json::Value,
    with_name: bool,
) -> Result<Vec<&'a str>, ArgvError> {
    let mut parts = vec![sub, destination(payload, "destination")?, "--json"];
    if let Some(path) = identity(payload)? {
        parts.extend(["--identity", path]);
    }
    if with_name {
        if let Some(name) = name(payload)? {
            parts.extend(["--name", name]);
        }
    }
    if host_password(verb, payload)?.is_some() {
        parts.push("--password-stdin");
    }
    // `check` restarts nothing, and has no such flag.
    if verb != Verb::HostCheck && flag(payload, CLOSE_CONSOLES)? {
        parts.push("--yes");
    }
    Ok(parts)
}

/// The words after `host` for `remove`.
fn remove_argv(payload: &serde_json::Value) -> Result<Vec<&str>, ArgvError> {
    let mut parts = vec!["remove", destination(payload, "host")?, "--json"];
    if flag(payload, "rotate_token")? {
        parts.push("--rotate-token");
    }
    if flag(payload, "uninstall")? {
        parts.push("--uninstall");
    }
    if flag(payload, CLOSE_CONSOLES)? {
        parts.push("--yes");
    }
    Ok(parts)
}

/// The parts of `ralphy host update` that the update job runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdateStep {
    Prepare,
    /// The operator agreed to these facts, in the JSON that `Prepare` printed.
    Finish(String),
    Discard,
    /// Read how a `Finish` to this version ended, whose command is gone.
    Outcome(String),
}

/// Compose the `ralphy host update` of one step. The destination is the one that this daemon
/// saved when it paired with the host.
pub(crate) fn host_update_argv(destination: &str, step: &UpdateStep) -> Vec<String> {
    let mut argv = vec!["host", "update", destination, "--json", "--step"];
    match step {
        UpdateStep::Prepare => argv.push("prepare"),
        UpdateStep::Finish(facts) => argv.extend(["finish", "--agreed", facts]),
        UpdateStep::Discard => argv.push("discard"),
        UpdateStep::Outcome(sent) => argv.extend(["outcome", "--sent", sent]),
    }
    argv.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests;
