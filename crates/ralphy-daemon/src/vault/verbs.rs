//! The vault verbs: which registry verb is a vault verb, and the one function that runs it.
//! Each slice of the vault adds its verbs in a child module and its arms here.

use std::path::Path;

use super::capture;
use super::keystore::KeyStore;
use super::locate::{self, LocateError};
use crate::dispatch::Verb;
use crate::wording::failure_reply;
use crate::DaemonFailure;

mod cli;
mod entries;
mod open;
mod secrets;

/// A registry verb that acts on the vault of a checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VaultVerb {
    State,
    Create,
    Open,
    Attributes,
    List,
    Add,
    Remove,
    Ignore,
    Secrets,
    Reveal,
    SecretSave,
    SecretRemove,
    FieldRemove,
    Show,
    Env,
    Set,
}

impl VaultVerb {
    /// The vault verb `verb` is, or `None` for every other verb.
    pub(crate) fn of(verb: Verb) -> Option<VaultVerb> {
        VAULT_VERBS
            .iter()
            .find(|(registry, _)| *registry == verb)
            .map(|&(_, vault)| vault)
    }
}

/// Each vault verb of the registry, with its name here.
const VAULT_VERBS: &[(Verb, VaultVerb)] = &[
    (Verb::VaultState, VaultVerb::State),
    (Verb::VaultCreate, VaultVerb::Create),
    (Verb::VaultOpen, VaultVerb::Open),
    (Verb::VaultAttributes, VaultVerb::Attributes),
    (Verb::VaultList, VaultVerb::List),
    (Verb::VaultAdd, VaultVerb::Add),
    (Verb::VaultRemove, VaultVerb::Remove),
    (Verb::VaultIgnore, VaultVerb::Ignore),
    (Verb::VaultSecrets, VaultVerb::Secrets),
    (Verb::VaultReveal, VaultVerb::Reveal),
    (Verb::VaultSecretSave, VaultVerb::SecretSave),
    (Verb::VaultSecretRemove, VaultVerb::SecretRemove),
    (Verb::VaultFieldRemove, VaultVerb::FieldRemove),
    (Verb::VaultShow, VaultVerb::Show),
    (Verb::VaultEnv, VaultVerb::Env),
    (Verb::VaultSet, VaultVerb::Set),
];

/// Why a verb did not do its work: a catalog failure whose words never hold a password or a
/// value of the vault (D14).
pub(super) type Refusal = ralphy_wording::Failure;

/// Runs `verb` on the vault of the checkout at `checkout`, with the key store of the daemon
/// store `store_dir`, and returns its one reply. The caller has passed the access rule.
pub(crate) fn run(
    verb: VaultVerb,
    checkout: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
) -> serde_json::Value {
    let keys = KeyStore::in_store(store_dir);
    reply(verb, checkout, &keys, payload).unwrap_or_else(|failure| failure_reply(&failure))
}

/// Runs `verb`, which a bearer caller sent, on the vault of the checkout that holds the
/// payload's `cwd`, with the key store of the daemon store `store_dir`. The CLI cannot name
/// another checkout (D12). The caller has passed the access rule.
pub(crate) fn run_for_the_cli(
    verb: VaultVerb,
    registry_path: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
) -> serde_json::Value {
    cli_reply(verb, registry_path, store_dir, payload)
        .unwrap_or_else(|failure| failure_reply(&failure))
}

fn cli_reply(
    verb: VaultVerb,
    registry_path: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
) -> Result<serde_json::Value, Refusal> {
    let cwd = payload.get("cwd").and_then(serde_json::Value::as_str);
    let cwd = cwd.ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))?;
    let checkout = locate::checkout_holding(registry_path, Path::new(cwd)).map_err(|e| {
        let cause = e.to_string();
        match e {
            LocateError::OutsideProjects => DaemonFailure::VaultFolderOutsideProjects.failure(&[]),
            LocateError::Registry | LocateError::UnknownRepo | LocateError::UnknownCheckout(_) => {
                DaemonFailure::VaultCheckoutNotFound.failure(&[("cause", &cause)])
            }
        }
    })?;
    let keys = KeyStore::in_store(store_dir);
    cli::require_open(&checkout, &keys)?;
    match verb {
        VaultVerb::List => cli::list(&checkout, &keys),
        VaultVerb::Show | VaultVerb::Env | VaultVerb::Set | VaultVerb::Add => {
            reply(verb, &checkout, &keys, payload)
        }
        VaultVerb::State
        | VaultVerb::Create
        | VaultVerb::Open
        | VaultVerb::Attributes
        | VaultVerb::Remove
        | VaultVerb::Ignore
        | VaultVerb::Secrets
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove => Err(DaemonFailure::VaultOperatorOnly.failure(&[])),
    }
}

fn reply(
    verb: VaultVerb,
    checkout: &Path,
    keys: &KeyStore,
    payload: &serde_json::Value,
) -> Result<serde_json::Value, Refusal> {
    match verb {
        VaultVerb::State => open::state(checkout, keys),
        VaultVerb::Create => open::create(checkout, keys, payload),
        // An opened vault catches up with the changes made while it was closed (D9).
        VaultVerb::Open => {
            open::open(checkout, keys, payload).inspect(|_| capture::follow_running(checkout))
        }
        VaultVerb::Attributes => open::attributes(checkout),
        VaultVerb::List => entries::list(checkout, keys),
        VaultVerb::Add => entries::add(checkout, keys, payload),
        VaultVerb::Remove => entries::remove(checkout, keys, payload),
        VaultVerb::Ignore => entries::ignore(checkout, payload),
        VaultVerb::Secrets => secrets::list(checkout, keys),
        VaultVerb::Reveal => secrets::reveal(checkout, keys, payload),
        VaultVerb::SecretSave => secrets::save(checkout, keys, payload),
        VaultVerb::SecretRemove => secrets::remove_secret(checkout, keys, payload),
        VaultVerb::FieldRemove => secrets::remove_field(checkout, keys, payload),
        VaultVerb::Show => cli::show(checkout, keys, payload),
        VaultVerb::Env => cli::env(checkout, keys, payload),
        VaultVerb::Set => cli::set(checkout, keys, payload),
    }
}
