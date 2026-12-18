//! The kind of a process (ADR-0088 D7, amended 2026-11-16): part of the
//! agent, or a work process the agent left running. The kind comes from the
//! creation time of the process and the turns the agent state recorded.

use super::rows::ProcessRow;

/// One turn of the agent, in Unix milliseconds; `end` is `None` while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn {
    pub(crate) start: u64,
    pub(crate) end: Option<u64>,
}

impl Turn {
    fn holds(self, created: u64) -> bool {
        created >= self.start && self.end.is_none_or(|end| created < end)
    }
}

/// The turns a console's agent state recorded, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Turns {
    pub(crate) list: Vec<Turn>,
    /// Whether older turns were dropped: then a process born before the
    /// first turn kept may be born in a turn that is not known.
    pub(crate) dropped: bool,
}

/// What a console's agent state tells the registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Activity {
    /// `None` when the console has no turn source.
    pub(crate) turns: Option<Turns>,
    /// The operator's last input, in Unix seconds.
    pub(crate) last_input: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Agent,
    Work,
}

/// The kind of `row`. `agent_process` is true for the root of the console
/// and the agent its launcher started. A process whose turn cannot be told
/// is a work process.
pub(crate) fn kind(row: &ProcessRow, agent_process: bool, turns: Option<&Turns>) -> Kind {
    if agent_process {
        return Kind::Agent;
    }
    let (Some(created), Some(turns)) = (row.created, turns) else {
        return Kind::Work;
    };
    let Some(turn) = turns.list.iter().find(|t| t.holds(created)) else {
        return born_outside(created, turns);
    };
    match turn.end {
        Some(end) if alive_after(row, end) => Kind::Work,
        _ => Kind::Agent,
    }
}

/// Whether `row` was still alive at `end`, in Unix milliseconds.
fn alive_after(row: &ProcessRow, end: u64) -> bool {
    row.left_at
        .is_none_or(|left| left.saturating_mul(1000) > end)
}

fn born_outside(created: u64, turns: &Turns) -> Kind {
    let before_known = turns.list.first().is_none_or(|first| created < first.start);
    if turns.dropped && before_known {
        Kind::Work
    } else {
        Kind::Agent
    }
}
