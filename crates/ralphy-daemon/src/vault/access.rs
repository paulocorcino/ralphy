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
    if carries_password(verb) && !secret_ok {
        return Some(DaemonFailure::VaultPasswordInClear);
    }
    None
}

/// The verbs D10 gives the CLI. None of them is built yet; a hidden value goes only to the
/// operator (D14).
fn bearer_reaches(verb: VaultVerb) -> bool {
    match verb {
        VaultVerb::State
        | VaultVerb::Create
        | VaultVerb::Open
        | VaultVerb::Attributes
        | VaultVerb::List
        | VaultVerb::Add
        | VaultVerb::Remove
        | VaultVerb::Ignore
        | VaultVerb::Secrets
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove => false,
    }
}

fn carries_password(verb: VaultVerb) -> bool {
    match verb {
        VaultVerb::Create | VaultVerb::Open => true,
        VaultVerb::State
        | VaultVerb::Attributes
        | VaultVerb::List
        | VaultVerb::Add
        | VaultVerb::Remove
        | VaultVerb::Ignore
        | VaultVerb::Secrets
        | VaultVerb::Reveal
        | VaultVerb::SecretSave
        | VaultVerb::SecretRemove
        | VaultVerb::FieldRemove => false,
    }
}
