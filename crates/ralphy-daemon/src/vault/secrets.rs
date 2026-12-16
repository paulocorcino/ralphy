//! The vault secrets: named records of text and hidden fields, with their earlier values
//! (ADR-0092 D4, D8). No I/O. An error names a secret or a field, never a value (D14).

use super::body::{Body, Field, FieldKind, Secret, Value};
use super::entries::{self, EARLIER_VERSIONS, VAULT_LIMIT};

/// The field a new secret starts with.
const FIRST_FIELD: &str = "value";
/// The vault profile every vault has, which a command gets when it names none (ADR-0092 D17).
pub(crate) const DEV_PROFILE: &str = "dev";
/// The most characters of a vault profile name.
const PROFILE_LIMIT: usize = 32;

/// One field as a save gives it. A field without a `value` keeps its current one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FieldInput<'a> {
    pub(crate) name: &'a str,
    pub(crate) kind: FieldKind,
    /// The environment variable the value is given as; `None` or empty for none.
    pub(crate) env: Option<&'a str>,
    pub(crate) value: Option<&'a str>,
}

/// Why a secret was not changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum SecretError {
    #[error("a secret or a field has an empty name or a control character in it")]
    BadName,
    #[error("a field is named twice")]
    FieldTwice,
    #[error("the variable name of the field {field} is not a variable name")]
    BadVariable { field: String },
    #[error("the fields {first} and {second} have the same variable name")]
    SameVariable { first: String, second: String },
    #[error("the vault is full: its current values pass 20 MB")]
    VaultFull,
    #[error("the vault has no secret with this name")]
    NoSecret,
    #[error("the secret has no field with this name")]
    NoField,
    #[error("a secret keeps at least one field")]
    LastField,
    #[error("the hidden field {field} becomes a text field only with a new value")]
    KindNeedsValue { field: String },
    #[error("{profile} is not a profile name")]
    BadProfile { profile: String },
}

/// A new secret: one hidden field named `value`, with no value yet.
pub(crate) fn new_secret(name: &str) -> Secret {
    Secret {
        name: name.to_owned(),
        fields: vec![Field {
            name: FIRST_FIELD.to_owned(),
            kind: FieldKind::Hidden,
            env: None,
            values: Vec::new(),
        }],
        profiles: Vec::new(),
    }
}

/// Saves `fields` into the secret `name`, which is made when the vault has none, and returns
/// how many earlier versions and values were dropped to make room. A refused save changes
/// nothing.
pub(crate) fn save(
    body: &mut Body,
    name: &str,
    fields: &[FieldInput<'_>],
    time: &str,
) -> Result<usize, SecretError> {
    check_inputs(name, fields)?;
    let mut changed = body.clone();
    let secret = secret_to_save(&mut changed, name, fields.is_empty());
    for input in fields {
        apply(secret, input, time)?;
    }
    check_variables(secret)?;
    if entries::current_total(&changed) > VAULT_LIMIT {
        return Err(SecretError::VaultFull);
    }
    *body = changed;
    Ok(entries::make_room(body))
}

/// The current value of the field `field` of the secret `secret`, if it has one.
pub(crate) fn reveal<'a>(
    body: &'a Body,
    secret: &str,
    field: &str,
) -> Result<Option<&'a str>, SecretError> {
    let found = find(body, secret).ok_or(SecretError::NoSecret)?;
    let field = found.fields.iter().find(|f| f.name == field);
    let field = field.ok_or(SecretError::NoField)?;
    Ok(field.values.last().map(|v| v.value.as_str()))
}

/// Takes the secret `name`, with every value of its fields, out of the body.
pub(crate) fn remove_secret(body: &mut Body, name: &str) -> Result<(), SecretError> {
    let before = body.secrets.len();
    body.secrets.retain(|s| s.name != name);
    if body.secrets.len() == before {
        return Err(SecretError::NoSecret);
    }
    Ok(())
}

/// Takes the field `field`, with its values, out of the secret `secret`; the last field stays.
pub(crate) fn remove_field(body: &mut Body, secret: &str, field: &str) -> Result<(), SecretError> {
    let found = body.secrets.iter_mut().find(|s| s.name == secret);
    let found = found.ok_or(SecretError::NoSecret)?;
    if !found.fields.iter().any(|f| f.name == field) {
        return Err(SecretError::NoField);
    }
    if found.fields.len() == 1 {
        return Err(SecretError::LastField);
    }
    found.fields.retain(|f| f.name != field);
    Ok(())
}

/// Whether `name` is a vault profile name: `^[a-z0-9][a-z0-9_-]{0,31}$`, so it passes as an
/// argument of the CLI and in `RALPHY_VAULT=REPO/PROFILE` unquoted.
pub(crate) fn is_profile(name: &str) -> bool {
    let lower_or_digit = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let mut chars = name.chars();
    chars.next().is_some_and(lower_or_digit)
        && name.len() <= PROFILE_LIMIT
        && chars.all(|c| lower_or_digit(c) || c == '-' || c == '_')
}

/// Refuses a list of profiles with a name that is not a profile name.
pub(crate) fn check_profiles(profiles: &[String]) -> Result<(), SecretError> {
    match profiles.iter().find(|p| !is_profile(p)) {
        Some(bad) => Err(SecretError::BadProfile {
            profile: bad.clone(),
        }),
        None => Ok(()),
    }
}

/// Puts the secret `name` in exactly `profiles`, each once, in their order. The caller checks
/// them with [`check_profiles`] before it changes the body.
pub(crate) fn set_profiles(body: &mut Body, name: &str, profiles: &[String]) {
    let Some(secret) = body.secrets.iter_mut().find(|s| s.name == name) else {
        return;
    };
    secret.profiles.clear();
    for profile in profiles {
        if !secret.profiles.contains(profile) {
            secret.profiles.push(profile.clone());
        }
    }
}

fn find<'a>(body: &'a Body, name: &str) -> Option<&'a Secret> {
    body.secrets.iter().find(|s| s.name == name)
}

/// The secret a save changes: the one the body has, or a new one at its end. A new secret
/// that the save gives no field starts as [`new_secret`]; else it starts with no field.
fn secret_to_save<'a>(body: &'a mut Body, name: &str, no_fields: bool) -> &'a mut Secret {
    if find(body, name).is_none() {
        let mut made = new_secret(name);
        if !no_fields {
            made.fields.clear();
        }
        body.secrets.push(made);
    }
    body.secrets
        .iter_mut()
        .find(|s| s.name == name)
        .expect("the secret was found or pushed just above")
}

fn check_inputs(name: &str, fields: &[FieldInput<'_>]) -> Result<(), SecretError> {
    if !is_name(name) || !fields.iter().all(|f| is_name(f.name)) {
        return Err(SecretError::BadName);
    }
    let mut names: Vec<&str> = fields.iter().map(|f| f.name).collect();
    names.sort_unstable();
    if names.windows(2).any(|pair| pair.first() == pair.last()) {
        return Err(SecretError::FieldTwice);
    }
    let bad = fields.iter().find(|f| {
        f.env
            .is_some_and(|env| !env.is_empty() && !is_variable(env))
    });
    match bad {
        Some(f) => Err(SecretError::BadVariable {
            field: f.name.to_owned(),
        }),
        None => Ok(()),
    }
}

fn is_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(char::is_control)
}

/// A letter or `_`, then letters, digits and `_`: a name every shell takes.
fn is_variable(env: &str) -> bool {
    let mut chars = env.chars();
    let first = chars.next();
    first.is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Sets the kind and the variable of the field `input` names, which is made when the secret
/// has none, and records its value when it differs from the current one.
fn apply(secret: &mut Secret, input: &FieldInput<'_>, time: &str) -> Result<(), SecretError> {
    if !secret.fields.iter().any(|f| f.name == input.name) {
        secret.fields.push(Field {
            name: input.name.to_owned(),
            kind: input.kind,
            ..Field::default()
        });
    }
    let field = secret
        .fields
        .iter_mut()
        .find(|f| f.name == input.name)
        .expect("the field was found or pushed just above");
    change_kind(field, input)?;
    field.env = input.env.filter(|env| !env.is_empty()).map(str::to_owned);
    let Some(value) = input.value else {
        return Ok(());
    };
    if field.values.last().is_some_and(|last| last.value == value) {
        return Ok(());
    }
    field.values.push(Value {
        value: value.to_owned(),
        time: time.to_owned(),
    });
    let excess = field.values.len().saturating_sub(EARLIER_VERSIONS + 1);
    field.values.drain(..excess);
    Ok(())
}

/// Gives `field` the kind of `input`. A new kind drops the values kept under the old one, and
/// a hidden field becomes a text field only with a new value, so a hidden value is never shown.
fn change_kind(field: &mut Field, input: &FieldInput<'_>) -> Result<(), SecretError> {
    if field.kind == input.kind {
        return Ok(());
    }
    if field.kind == FieldKind::Hidden && input.value.is_none() {
        return Err(SecretError::KindNeedsValue {
            field: input.name.to_owned(),
        });
    }
    field.kind = input.kind;
    field.values.clear();
    Ok(())
}

/// Refuses two fields of `secret` whose variable names are equal; Windows reads variable
/// names without case, so `a` and `A` are equal.
fn check_variables(secret: &Secret) -> Result<(), SecretError> {
    let named = secret
        .fields
        .iter()
        .filter_map(|f| f.env.as_deref().map(|env| (f.name.as_str(), env)));
    let named: Vec<(&str, &str)> = named.collect();
    for (at, (second, env)) in named.iter().enumerate() {
        let earlier = named.iter().take(at);
        if let Some((first, _)) = earlier
            .into_iter()
            .find(|(_, e)| e.eq_ignore_ascii_case(env))
        {
            return Err(SecretError::SameVariable {
                first: (*first).to_owned(),
                second: (*second).to_owned(),
            });
        }
    }
    Ok(())
}
