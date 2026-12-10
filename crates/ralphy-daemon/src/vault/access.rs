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
    let reached = match caller {
        VaultCaller::Operator => true,
        VaultCaller::Bearer => bearer_reaches(verb),
    };
    if !reached {
        return Some(DaemonFailure::VaultOperatorOnly);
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
        | VaultVerb::Secrets
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove => false,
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
