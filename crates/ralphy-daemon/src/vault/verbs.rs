//! The vault verbs: which registry verb is a vault verb, and the one function that runs it.
//! Each slice of the vault adds its verbs in a child module and its arms here.

use std::path::Path;

use super::capture;
use super::keystore::KeyStore;
use crate::dispatch::Verb;
use crate::wording::failure_reply;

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
    let reply = match verb {
        VaultVerb::State => open::state(checkout, &keys),
        VaultVerb::Create => open::create(checkout, &keys, payload),
        // An opened vault catches up with the changes made while it was closed (D9).
        VaultVerb::Open => {
            open::open(checkout, &keys, payload).inspect(|_| capture::follow_running(checkout))
        }
        VaultVerb::Attributes => open::attributes(checkout),
        VaultVerb::List => entries::list(checkout, &keys),
        VaultVerb::Add => entries::add(checkout, &keys, payload),
        VaultVerb::Remove => entries::remove(checkout, &keys, payload),
        VaultVerb::Ignore => entries::ignore(checkout, payload),
        VaultVerb::Secrets => secrets::list(checkout, &keys),
        VaultVerb::Reveal => secrets::reveal(checkout, &keys, payload),
        VaultVerb::SecretSave => secrets::save(checkout, &keys, payload),
        VaultVerb::SecretRemove => secrets::remove_secret(checkout, &keys, payload),
        VaultVerb::FieldRemove => secrets::remove_field(checkout, &keys, payload),
    };
    reply.unwrap_or_else(|failure| failure_reply(&failure))
}
