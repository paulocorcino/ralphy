//! The access rule of the vault verbs (ADR-0092 D10, amendment 2026-12-10): the one place a
//! verb decides which callers reach it. A handler never decides it.

use super::VaultVerb;
use crate::audit::Actor;
use crate::DaemonFailure;

/// Who sent a vault verb, as far as the daemon can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VaultCaller {
    /// A request with no `Authorization` header that passed the guard: a browser session, or
    /// a loopback request under the `Localhost` policy.
    Operator,
    /// A request with the daemon token: the CLI on this computer or a peer's daemon, which
    /// the daemon cannot tell apart.
    Bearer,
    /// A verb that a peer's daemon relayed for the operator of its ADE (D10a). `granted` says
    /// whether it came with a live relay grant of its checkout.
    Relay { granted: bool },
}

impl VaultCaller {
    /// The caller of a request, from what the audit layer found in it.
    pub(crate) fn of(actor: Actor) -> VaultCaller {
        match actor {
            Actor::Bearer => VaultCaller::Bearer,
            Actor::Device | Actor::Unknown => VaultCaller::Operator,
        }
    }
}

/// Why `caller` may not send `verb`, or `None` when it may. `secret_ok` says whether the
/// request may carry a secret (`request_may_carry_a_secret`).
pub(crate) fn refusal(
    verb: VaultVerb,
    caller: VaultCaller,
    secret_ok: bool,
) -> Option<DaemonFailure> {
    let refused = match caller {
        VaultCaller::Operator => None,
        VaultCaller::Bearer => (!bearer_reaches(verb)).then_some(DaemonFailure::VaultOperatorOnly),
        VaultCaller::Relay { granted } => {
            let reached = granted || ungranted_relay(verb) != Ungranted::Refused;
            (!reached).then_some(DaemonFailure::VaultPasswordAgain)
        }
    };
    if refused.is_some() {
        return refused;
    }
    if secret_ok {
        return None;
    }
    match carried_secret(verb) {
        CarriedSecret::Password => Some(DaemonFailure::VaultPasswordInClear),
        CarriedSecret::HiddenValue => Some(DaemonFailure::VaultSecretInClear),
        CarriedSecret::Nothing => None,
    }
}

/// A write that a main daemon relays to this daemon, its peer, for a restore the operator
/// started (ADR-0072 D8 and ADR-0103 D12, amendments 2026-12-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeerWrite {
    /// A version of a cloud copy written as the vault; `vault_there` says whether the checkout
    /// has a vault it replaces.
    Install { vault_there: bool },
    /// One entry of an opened cloud copy written as a file of the checkout.
    RestoreEntry,
}

/// Why a peer write may not run, or `None` when it may. `granted` says whether it came with a
/// live relay grant of its checkout; `secret_ok` whether the request may carry a secret.
pub(crate) fn peer_write_refusal(
    write: PeerWrite,
    granted: bool,
    secret_ok: bool,
) -> Option<DaemonFailure> {
    match write {
        // A lost vault has no vault to open, so no grant can exist: as `vault.create`, an
        // install where no vault is needs none.
        PeerWrite::Install { vault_there } => {
            (vault_there && !granted).then_some(DaemonFailure::VaultPasswordAgain)
        }
        PeerWrite::RestoreEntry if !granted => Some(DaemonFailure::VaultPasswordAgain),
        PeerWrite::RestoreEntry => (!secret_ok).then_some(DaemonFailure::VaultSecretInClear),
    }
}

/// The verbs D10 gives the CLI: `list`, `show`, `run` (`vault.env`), `set` and `add`. A hidden
/// value reaches a bearer only in the reply of `vault.env`, for the command it runs (D11, D14).
/// Restore is the ADE's only.
pub(super) fn bearer_reaches(verb: VaultVerb) -> bool {
    match verb {
        VaultVerb::List | VaultVerb::Show | VaultVerb::Env | VaultVerb::Set | VaultVerb::Add => {
            true
        }
        VaultVerb::State
        | VaultVerb::Create
        | VaultVerb::Open
        | VaultVerb::Attributes
        | VaultVerb::Check
        | VaultVerb::Password
        // A file outside the checkout stays the operator's to add, even though the CLI adds files.
        | VaultVerb::AddOutside
        | VaultVerb::Remove
        | VaultVerb::Ignore
        | VaultVerb::Read
        | VaultVerb::Restore
        | VaultVerb::Sides
        | VaultVerb::Pick
        | VaultVerb::Other
        | VaultVerb::Copy
        | VaultVerb::Discard
        // Send now and the exclusion are operator writes (ADR-0103).
        | VaultVerb::CloudSend
        | VaultVerb::CloudExclude
        // Picking a version deletes the other heads of the cloud copy (ADR-0103 D11).
        | VaultVerb::CloudPick
        | VaultVerb::Secrets
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove => false,
    }
}

/// What a relay with no grant of its checkout may do with a verb (D10a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ungranted {
    /// The verb needs no grant.
    Reaches,
    /// The verb gives the password, and makes a grant when the password is right.
    GivesThePassword,
    Refused,
}

/// What a relay with no grant may do with `verb`: read the state, and give the password.
pub(crate) fn ungranted_relay(verb: VaultVerb) -> Ungranted {
    match verb {
        VaultVerb::State => Ungranted::Reaches,
        VaultVerb::Create | VaultVerb::Open | VaultVerb::Check => Ungranted::GivesThePassword,
        VaultVerb::Attributes
        | VaultVerb::Password
        | VaultVerb::List
        | VaultVerb::Add
        | VaultVerb::AddOutside
        | VaultVerb::Remove
        | VaultVerb::Ignore
        | VaultVerb::Secrets
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove
        | VaultVerb::Show
        | VaultVerb::Env
        | VaultVerb::Set
        | VaultVerb::Read
        | VaultVerb::Restore
        | VaultVerb::Sides
        | VaultVerb::Pick
        | VaultVerb::Other
        | VaultVerb::Copy
        | VaultVerb::Discard
        | VaultVerb::CloudSend
        | VaultVerb::CloudExclude
        | VaultVerb::CloudPick => Ungranted::Refused,
    }
}

/// The secret that the request or the reply of a verb may carry.
enum CarriedSecret {
    /// The vault password.
    Password,
    /// The value of a field, or the content of an entry (D14): a restore that waits to replace
    /// a file replies both texts.
    HiddenValue,
    Nothing,
}

fn carried_secret(verb: VaultVerb) -> CarriedSecret {
    match verb {
        VaultVerb::Create | VaultVerb::Open | VaultVerb::Check | VaultVerb::Password => {
            CarriedSecret::Password
        }
        VaultVerb::Read
        | VaultVerb::Restore
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::Env
        | VaultVerb::Set => CarriedSecret::HiddenValue,
        VaultVerb::State
        | VaultVerb::Attributes
        | VaultVerb::List
        | VaultVerb::Add
        | VaultVerb::AddOutside
        | VaultVerb::Remove
        | VaultVerb::Ignore
        | VaultVerb::Sides
        | VaultVerb::Pick
        | VaultVerb::Other
        | VaultVerb::Copy
        | VaultVerb::Discard
        | VaultVerb::CloudSend
        | VaultVerb::CloudExclude
        | VaultVerb::CloudPick
        | VaultVerb::Secrets
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove
        | VaultVerb::Show => CarriedSecret::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verb_with_a_hidden_value_is_refused_where_a_secret_may_not_travel() {
        let verbs = [
            VaultVerb::Reveal,
            VaultVerb::SecretSave,
            VaultVerb::Env,
            VaultVerb::Set,
        ];
        for verb in verbs {
            let refused = refusal(verb, VaultCaller::Operator, false);
            assert_eq!(refused, Some(DaemonFailure::VaultSecretInClear));
            assert_eq!(refusal(verb, VaultCaller::Operator, true), None);
        }
    }

    #[test]
    fn the_secret_list_carries_no_hidden_value() {
        assert_eq!(
            refusal(VaultVerb::Secrets, VaultCaller::Operator, false),
            None
        );
    }
}
