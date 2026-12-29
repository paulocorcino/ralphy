//! What stops the update of a host, what the operator must agree to, and what they only read
//! (ADR-0067, amendment of 2026-12-29, V5). The host gives facts; this rule is the only place
//! that decides on them.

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
    let no_space = facts
        .needs_bytes
        .zip(facts.free_bytes)
        .map(|(needs, free)| free < needs);
    let answers = [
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
    let of_facts = not_good.map(|(question, action, bad)| Finding {
        question,
        action,
        known: bad.is_some(),
    });
    version_finding(host).into_iter().chain(of_facts).collect()
}

/// The finding that needs only the two versions.
pub(super) fn version_finding(host: Order) -> Option<Finding> {
    let (action, known) = match host {
        Order::Older | Order::Same => return None,
        Order::Newer => (Action::Block, true),
        Order::Unknown => (Action::Ask, false),
    };
    Some(Finding {
        question: Question::HostIsNewer,
        action,
        known,
    })
}

/// Whether the update ends or disturbs more `now` than what the operator `agreed` to. What
/// was not known then was agreed to as not known.
pub(super) fn more_than(agreed: &Checklist, now: &Checklist) -> bool {
    let more = |then: Option<usize>, now: Option<usize>| match (then, now) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(then), Some(now)) => now > then,
    };
    more(agreed.consoles, now.consoles)
        || more(agreed.consoles_at_work, now.consoles_at_work)
        || more(agreed.runs, now.runs)
        || (agreed.person_present == Some(false) && now.person_present != Some(false))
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
