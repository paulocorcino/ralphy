//! What `ralphy host update` says: one or two short sentences, with the name of the host. The
//! technical cause is the source of the error, and the ADE shows it in a line of its own.

use anyhow::{anyhow, Error};

use super::super::consent::{ClosesConsoles, Consoles};
use super::super::ssh::{SshError, SshFailure};
use super::super::update_rule::{Action, Finding, Question};
use super::{Change, Decision};
use crate::update::checklist::Checklist;

/// An error in the words of the operator.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct Plain(pub(crate) String);

/// The parts of `e` for the ADE: the text, and the cause below it.
pub(crate) fn parts(e: &Error) -> (String, Option<String>) {
    if !e.is::<Plain>() {
        return (format!("{e:#}"), None);
    }
    let causes: Vec<String> = e.chain().skip(1).map(ToString::to_string).collect();
    (
        e.to_string(),
        Some(causes.join(": ")).filter(|c| !c.is_empty()),
    )
}

/// `e` with a text for the operator, when it has none of its own.
pub(super) fn in_plain_words(name: &str, e: Error) -> Error {
    if e.is::<Plain>() || e.is::<ClosesConsoles>() {
        return e;
    }
    let ssh = e.chain().find_map(|c| c.downcast_ref::<SshError>());
    let text = match ssh.map(|ssh| ssh.kind) {
        Some(SshFailure::Unreachable) => {
            format!("cannot connect to {name}. Check that it is on and on this network")
        }
        Some(SshFailure::HostKeyUnknown | SshFailure::HostKeyChanged) => {
            format!("the SSH key of {name} is new or different. Add the host again to check it")
        }
        Some(SshFailure::AuthRefused | SshFailure::PasswordRefused | SshFailure::Prompt) => {
            format!("{name} refused the sign-in. Add the host again to sign in")
        }
        Some(SshFailure::Other) => format!("the connection to {name} failed. Try again"),
        None => format!("could not update {name}"),
    };
    e.context(Plain(text))
}

pub(super) fn versions(name: &str, decision: &Decision) -> String {
    format!("Update {name} from {} to {}.", decision.from, decision.to)
}

pub(super) fn more_work(name: &str) -> Plain {
    Plain(format!(
        "new work started on {name}, so it was not updated. Start the update again"
    ))
}

pub(super) fn another_computer(name: &str, version: &str) -> Error {
    anyhow!("the host has a copy of {version}").context(Plain(format!(
        "another computer is updating {name}. Try again later"
    )))
}

pub(super) fn blocked_by(name: &str, finding: Finding) -> Plain {
    Plain(match (finding.question, finding.known) {
        (Question::HostIsNewer, _) => {
            format!("{name} has a newer version. Update this computer first")
        }
        (Question::NoSpace, true) => format!("not enough disk space on {name}"),
        (Question::NoSpace, false) => format!("could not read the free disk space of {name}"),
        (Question::UpdateInProgress, true) => {
            format!("another update of {name} is running. Try again later")
        }
        (Question::UpdateInProgress, false) => {
            format!("could not check if another update of {name} is running")
        }
        (
            Question::HasWork
            | Question::PersonPresent
            | Question::OtherProgram
            | Question::NoStartAfterReboot,
            _,
        ) => format!("{name} cannot be updated"),
    })
}

pub(super) fn informs_of(change: &Change, finding: Finding, facts: &Checklist) -> String {
    let name = &change.name;
    match (finding.question, finding.known) {
        (Question::OtherProgram, true) => {
            format!("Ralphy on {name} moves to {}.", change.offer.folder)
        }
        (Question::OtherProgram, false) if facts.daemon_runs => {
            format!("Could not read where Ralphy is installed on {name}.")
        }
        (Question::OtherProgram, false) => format!("Ralphy is not running on {name}."),
        (
            Question::HostIsNewer
            | Question::NoSpace
            | Question::UpdateInProgress
            | Question::HasWork
            | Question::PersonPresent
            | Question::NoStartAfterReboot,
            true,
        ) => format!("Ralphy does not start by itself when {name} restarts."),
        (
            Question::HostIsNewer
            | Question::NoSpace
            | Question::UpdateInProgress
            | Question::HasWork
            | Question::PersonPresent
            | Question::NoStartAfterReboot,
            false,
        ) => format!("Could not check if Ralphy starts by itself when {name} restarts."),
    }
}

/// What the operator must agree to; `None` when the update ends nothing. The versions are
/// before it.
pub(super) fn question(name: &str, found: &[Finding], facts: &Checklist) -> Option<String> {
    let asks = found.iter().filter(|f| f.action == Action::Ask);
    let mut lines: Vec<String> = asks.flat_map(|f| asks_about(name, *f, facts)).collect();
    let consoles = match facts.consoles {
        Some(0) => Consoles::None,
        Some(n) => Consoles::Open(n),
        None => Consoles::NotKnown,
    };
    lines.extend(consoles.ended_on(name));
    (!lines.is_empty()).then(|| lines.join(". "))
}

fn asks_about(name: &str, finding: Finding, facts: &Checklist) -> Vec<String> {
    let line = match (finding.question, finding.known) {
        (Question::HostIsNewer, _) => format!("The version on {name} may be newer"),
        (Question::HasWork, true) => return work(facts),
        (Question::HasWork, false) => "An agent may still be working there".to_owned(),
        (
            Question::PersonPresent
            | Question::NoSpace
            | Question::UpdateInProgress
            | Question::OtherProgram
            | Question::NoStartAfterReboot,
            true,
        ) => "Someone is using Ralphy there now".to_owned(),
        (
            Question::PersonPresent
            | Question::NoSpace
            | Question::UpdateInProgress
            | Question::OtherProgram
            | Question::NoStartAfterReboot,
            false,
        ) => "Someone may be using Ralphy there now".to_owned(),
    };
    vec![line]
}

fn work(facts: &Checklist) -> Vec<String> {
    let agents = match facts.consoles_at_work {
        None | Some(0) => None,
        Some(1) => Some("1 agent is still working there".to_owned()),
        Some(n) => Some(format!("{n} agents are still working there")),
    };
    let runs = match facts.runs {
        None | Some(0) => None,
        Some(1) => Some("1 run is still active there".to_owned()),
        Some(n) => Some(format!("{n} runs are still active there")),
    };
    agents.into_iter().chain(runs).collect()
}
