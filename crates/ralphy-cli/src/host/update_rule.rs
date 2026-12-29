//! What stops the update of a host, what the operator must agree to, and what they only read
//! (ADR-0067, amendment of 2026-12-29, V5). The host gives facts; this rule is the only place
//! that decides on them.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the update of a host, the next slice of #1602, calls it"
    )
)]

use ralphy_release::Order;

use crate::update::checklist::Checklist;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Question {
    HostIsNewer,
    NoSpace,
    UpdateInProgress,
    HasWork,
    PersonPresent,
    /// The daemon runs from another folder than the one that the update writes.
    OtherProgram,
    NoStartAfterReboot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Block,
    Ask,
    Inform,
}

/// A question whose answer is not good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Finding {
    pub(super) question: Question,
    pub(super) action: Action,
    /// `false`: the host did not give the fact.
    pub(super) known: bool,
}

/// The findings for a host whose version stands as `host` against the version that this
/// computer sends. An answer that is not known counts as a bad one, except the order of two
/// versions: the operator can know it.
pub(super) fn findings(host: Order, facts: &Checklist) -> Vec<Finding> {
    let newer = match host {
        Order::Newer => Some(true),
        Order::Older | Order::Same => Some(false),
        Order::Unknown => None,
    };
    let unordered = newer.is_none();
    let no_space = facts
        .needs_bytes
        .zip(facts.free_bytes)
        .map(|(needs, free)| free < needs);
    let version = if unordered {
        Action::Ask
    } else {
        Action::Block
    };
    let answers = [
        (Question::HostIsNewer, version, newer),
        (Question::NoSpace, Action::Block, no_space),
        (
            Question::UpdateInProgress,
            Action::Block,
            facts.update_in_progress,
        ),
        (Question::HasWork, Action::Ask, has_work(facts)),
        (Question::PersonPresent, Action::Ask, facts.person_present),
        (
            Question::OtherProgram,
            Action::Inform,
            facts.runs_from_here.map(|here| !here),
        ),
        (
            Question::NoStartAfterReboot,
            Action::Inform,
            facts.starts_again.map(|starts| !starts),
        ),
    ];
    let not_good = answers.into_iter().filter(|(.., bad)| *bad != Some(false));
    not_good
        .map(|(question, action, bad)| Finding {
            question,
            action,
            known: bad.is_some(),
        })
        .collect()
}

/// Work that is known is work, whatever else is not known.
fn has_work(facts: &Checklist) -> Option<bool> {
    let counts = [facts.consoles_at_work, facts.runs];
    if counts.iter().flatten().any(|count| *count > 0) {
        return Some(true);
    }
    let all_known = counts.iter().all(Option::is_some) && facts.consoles_silent == Some(0);
    all_known.then_some(false)
}

#[cfg(test)]
mod tests;
