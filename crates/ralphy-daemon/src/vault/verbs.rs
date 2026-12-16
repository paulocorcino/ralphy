//! The vault verbs: which registry verb is a vault verb, and the one function that runs it.
//! Each slice of the vault adds its verbs in a child module and its arms here.

use std::path::Path;

use super::access;
use super::capture;
use super::cloud;
use super::conflict as merge;
use super::keystore::KeyStore;
use super::locate::{self, LocateError};
use super::relay;
use ralphy_cloud_storage::CloudStorage;
use serde_json::json;

use crate::dispatch::Verb;
use crate::wording::failure_reply;
use crate::DaemonFailure;

mod cli;
mod conflict;
mod entries;
mod open;
mod password;
mod restore;
mod secrets;

pub(super) use entries::opens_as;
pub(super) use open::{read_optional, write_new, Written};

/// A registry verb that acts on the vault of a checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VaultVerb {
    State,
    Create,
    Open,
    Attributes,
    Check,
    Password,
    List,
    Add,
    /// `vault.add` of a file outside the checkout, by its absolute path.
    AddOutside,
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
    Read,
    Restore,
    Sides,
    Pick,
    Other,
    Copy,
    Discard,
    CloudSend,
    CloudExclude,
    CloudPick,
}

impl VaultVerb {
    /// The vault verb `verb` is, or `None` for every other verb.
    pub(crate) fn of(verb: Verb) -> Option<VaultVerb> {
        VAULT_VERBS
            .iter()
            .find(|(registry, _)| *registry == verb)
            .map(|&(_, vault)| vault)
    }

    /// The vault verb of a command: `vault.add` of an absolute path is [`VaultVerb::AddOutside`],
    /// so the access rule decides that add on its own.
    pub(crate) fn of_command(verb: Verb, payload: &serde_json::Value) -> Option<VaultVerb> {
        let vault = VaultVerb::of(verb)?;
        let path = payload.get("path").and_then(serde_json::Value::as_str);
        let outside = path.is_some_and(super::outside::is_outside);
        Some(if vault == VaultVerb::Add && outside {
            VaultVerb::AddOutside
        } else {
            vault
        })
    }
}

/// Each vault verb of the registry, with its name here.
const VAULT_VERBS: &[(Verb, VaultVerb)] = &[
    (Verb::VaultState, VaultVerb::State),
    (Verb::VaultCreate, VaultVerb::Create),
    (Verb::VaultOpen, VaultVerb::Open),
    (Verb::VaultAttributes, VaultVerb::Attributes),
    (Verb::VaultCheck, VaultVerb::Check),
    (Verb::VaultPassword, VaultVerb::Password),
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
    (Verb::VaultRead, VaultVerb::Read),
    (Verb::VaultRestore, VaultVerb::Restore),
    (Verb::VaultSides, VaultVerb::Sides),
    (Verb::VaultPick, VaultVerb::Pick),
    (Verb::VaultOther, VaultVerb::Other),
    (Verb::VaultCopy, VaultVerb::Copy),
    (Verb::VaultDiscard, VaultVerb::Discard),
    (Verb::VaultCloudSend, VaultVerb::CloudSend),
    (Verb::VaultCloudExclude, VaultVerb::CloudExclude),
    (Verb::VaultCloudPick, VaultVerb::CloudPick),
];

/// Why a verb did not do its work: a catalog failure whose words never hold a password or a
/// value of the vault (D14).
pub(super) type Refusal = ralphy_wording::Failure;

/// Runs `verb` on the vault of the checkout at `checkout`, with the key store of the daemon
/// store `store_dir`, and returns its one reply, with no storage provider (tests only).
#[cfg(test)]
pub(crate) fn run(
    verb: VaultVerb,
    checkout: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
) -> serde_json::Value {
    run_at(verb, checkout, store_dir, payload, jiff::Timestamp::now())
}

/// Runs `verb` with the storage provider of the daemon: `vault.cloud.send` sends to it, and
/// `vault.state` says what the last send did.
pub(crate) fn run_with_cloud(
    verb: VaultVerb,
    checkout: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
    storage: Option<&dyn CloudStorage>,
) -> serde_json::Value {
    let now = jiff::Timestamp::now();
    if verb == VaultVerb::CloudSend {
        return cloud_send(storage, checkout, store_dir, now);
    }
    if verb == VaultVerb::CloudExclude {
        return cloud_exclude(storage.is_some(), checkout, store_dir, payload);
    }
    if verb == VaultVerb::CloudPick {
        return cloud_pick(storage, checkout, store_dir, payload);
    }
    let mut reply = run_at(verb, checkout, store_dir, payload, now);
    if verb == VaultVerb::State {
        if let Some(storage) = storage {
            cloud::look_for_conflict(storage, checkout);
        }
        if let Some(object) = reply.as_object_mut() {
            let cloud = cloud::cloud_object(storage.is_some(), checkout, store_dir);
            object.insert("cloud".to_owned(), cloud);
        }
    }
    reply
}

/// The reply of `vault.cloud.send` at the time `now`.
pub(super) fn cloud_send(
    storage: Option<&dyn CloudStorage>,
    checkout: &Path,
    store_dir: &Path,
    now: jiff::Timestamp,
) -> serde_json::Value {
    let Some(storage) = storage else {
        let cloud = cloud::cloud_object(false, checkout, store_dir);
        return json!({ "status": "ok", "cloud": cloud });
    };
    match cloud::send(storage, checkout, store_dir, &host_name(), now) {
        Ok(cloud) => json!({ "status": "ok", "cloud": cloud }),
        Err(cloud::SendError::Body(e)) => failure_reply(&entries::body_refusal(&e)),
        Err(cloud::SendError::Disk(e)) => {
            failure_reply(&open::failed("recording the cloud send", &e))
        }
    }
}

/// The reply of `vault.cloud.exclude {"excluded": bool}`: the vault of `checkout` is kept out
/// of the sends after each change, or taken back into them.
fn cloud_exclude(
    available: bool,
    checkout: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
) -> serde_json::Value {
    let Some(excluded) = payload.get("excluded").and_then(serde_json::Value::as_bool) else {
        return failure_reply(&DaemonFailure::VaultBadOptions.failure(&[]));
    };
    match cloud::exclude(checkout, store_dir, excluded) {
        Ok(()) => {
            let cloud = cloud::cloud_object(available, checkout, store_dir);
            json!({ "status": "ok", "cloud": cloud })
        }
        Err(cloud::SendError::Body(e)) => failure_reply(&entries::body_refusal(&e)),
        Err(cloud::SendError::Disk(e)) => {
            failure_reply(&open::failed("recording the cloud exclusion", &e))
        }
    }
}

/// The reply of `vault.cloud.pick {"version": "<name>"}`: that head of the cloud copy is kept
/// and the other heads are deleted (ADR-0103 D11).
fn cloud_pick(
    storage: Option<&dyn CloudStorage>,
    checkout: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
) -> serde_json::Value {
    let version = payload.get("version").and_then(serde_json::Value::as_str);
    let (Some(storage), Some(version)) = (storage, version) else {
        return failure_reply(&DaemonFailure::VaultBadOptions.failure(&[]));
    };
    match cloud::pick(storage, checkout, store_dir, version) {
        Ok(()) => {
            let cloud = cloud::cloud_object(true, checkout, store_dir);
            json!({ "status": "ok", "cloud": cloud })
        }
        Err(cloud::PickError::NotAHead) => {
            failure_reply(&DaemonFailure::VaultBadOptions.failure(&[]))
        }
        Err(cloud::PickError::Storage(e)) => {
            let e = anyhow::Error::new(e);
            failure_reply(&open::failed(
                "deleting the other versions of the cloud copy",
                &e,
            ))
        }
        Err(cloud::PickError::Disk(e)) => {
            failure_reply(&open::failed("recording the picked version", &e))
        }
    }
}

/// The host name of a version: the name of this daemon, or [`super::NO_IDENTITY_HOST`].
pub(crate) fn host_name() -> String {
    match crate::identity::load_current() {
        Ok(Some(identity)) => identity.name,
        Ok(None) => super::NO_IDENTITY_HOST.to_owned(),
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the daemon identity is unreadable"
            );
            super::NO_IDENTITY_HOST.to_owned()
        }
    }
}

/// Runs `verb` at the time `now`, which the password check records.
pub(super) fn run_at(
    verb: VaultVerb,
    checkout: &Path,
    store_dir: &Path,
    payload: &serde_json::Value,
    now: jiff::Timestamp,
) -> serde_json::Value {
    if verb == VaultVerb::CloudSend {
        return cloud_send(None, checkout, store_dir, now);
    }
    if verb == VaultVerb::CloudExclude {
        return cloud_exclude(false, checkout, store_dir, payload);
    }
    if verb == VaultVerb::CloudPick {
        return cloud_pick(None, checkout, store_dir, payload);
    }
    let keys = KeyStore::in_store(store_dir);
    reply(verb, checkout, &keys, payload, now).unwrap_or_else(|failure| failure_reply(&failure))
}

/// Runs `verb`, which a bearer caller sent, on the vault of the checkout that holds the
/// payload's `in`, else its `cwd`, with the key store of the daemon store `store_dir`. The CLI
/// names a checkout only by a folder (D12). The caller has passed the access rule.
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
    let folder = cli_folder(registry_path, payload)?;
    let checkout = locate::checkout_holding(registry_path, Path::new(folder))
        .map_err(|e| locate_refusal(&e))?;
    let keys = KeyStore::in_store(store_dir);
    cli::require_open(&checkout, &keys)?;
    if !access::bearer_reaches(verb) {
        return Err(DaemonFailure::VaultOperatorOnly.failure(&[]));
    }
    if verb == VaultVerb::List {
        return cli::list(&checkout, &keys);
    }
    reply(verb, &checkout, &keys, payload, jiff::Timestamp::now())
}

/// The folder whose checkout a verb of the CLI uses: the payload's `in`, else its `cwd`. An
/// agent worktree keeps the vault of its own repo, so `in` from one is refused (D12).
fn cli_folder<'a>(
    registry_path: &Path,
    payload: &'a serde_json::Value,
) -> Result<&'a str, Refusal> {
    let bad = || DaemonFailure::VaultBadOptions.failure(&[]);
    let cwd = payload.get("cwd").and_then(serde_json::Value::as_str);
    let cwd = cwd.ok_or_else(bad)?;
    let named = match payload.get("in") {
        None | Some(serde_json::Value::Null) => return Ok(cwd),
        Some(named) => named.as_str().ok_or_else(bad)?,
    };
    if locate::in_agent_worktree(registry_path, Path::new(cwd)) {
        return Err(DaemonFailure::VaultInFromWorktree.failure(&[]));
    }
    Ok(named)
}

fn locate_refusal(e: &LocateError) -> Refusal {
    let cause = e.to_string();
    match e {
        LocateError::OutsideProjects => DaemonFailure::VaultFolderOutsideProjects.failure(&[]),
        LocateError::Registry | LocateError::UnknownRepo | LocateError::UnknownCheckout(_) => {
            DaemonFailure::VaultCheckoutNotFound.failure(&[("cause", &cause)])
        }
    }
}

fn reply(
    verb: VaultVerb,
    checkout: &Path,
    keys: &KeyStore,
    payload: &serde_json::Value,
    now: jiff::Timestamp,
) -> Result<serde_json::Value, Refusal> {
    match verb {
        VaultVerb::State => open::state(checkout, keys),
        VaultVerb::Create => open::create(checkout, keys, payload),
        // An opened vault catches up with the changes made while it was closed (D9), and
        // drops the identity a merge conflict set aside (D16).
        VaultVerb::Open => open::open(checkout, keys, payload).inspect(|_| {
            merge::opened(checkout, keys);
            capture::follow_running(checkout);
        }),
        VaultVerb::Attributes => open::attributes(checkout),
        VaultVerb::Check => password::check(checkout, keys, payload, now),
        // A new password, or a pick of a whole vault, ends the relay grants (D10a).
        VaultVerb::Password => ending_grants(
            checkout,
            keys,
            password::change(checkout, keys, payload, now),
        ),
        VaultVerb::List => entries::list(checkout, keys),
        VaultVerb::Add | VaultVerb::AddOutside => entries::add(checkout, keys, payload),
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
        VaultVerb::Read => restore::read(checkout, keys, payload),
        VaultVerb::Restore => restore::restore(checkout, keys, payload),
        VaultVerb::Sides => conflict::sides(checkout, keys),
        VaultVerb::Pick => ending_grants(checkout, keys, conflict::pick(checkout, keys, payload))
            .inspect(|_| capture::follow_running(checkout)),
        VaultVerb::Other => conflict::other(checkout, keys),
        VaultVerb::Copy => conflict::copy(checkout, keys, payload),
        VaultVerb::Discard => conflict::discard(checkout, keys),
        // `run_at` answers it, and the CLI may not send it.
        VaultVerb::CloudSend | VaultVerb::CloudExclude | VaultVerb::CloudPick => {
            Err(DaemonFailure::VaultBadOptions.failure(&[]))
        }
    }
}

/// The reply of a verb that did its work, once the relay grants of `checkout` have ended.
fn ending_grants(
    checkout: &Path,
    keys: &KeyStore,
    done: Result<serde_json::Value, Refusal>,
) -> Result<serde_json::Value, Refusal> {
    let reply = done?;
    relay::end_checkout(keys, checkout).map_err(|e| open::failed("ending the relay grants", &e))?;
    Ok(reply)
}
