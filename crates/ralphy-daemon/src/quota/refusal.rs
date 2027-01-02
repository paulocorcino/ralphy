//! A refused call wins over the used percent (ADR-0098, build note of
//! 2027-01-02): Grok Build refused two accounts with about half of the plan
//! used, and its read-out did not say so.

use jiff::Timestamp;

use super::QuotaState;
use crate::agent_state::Stopped;
use crate::attention::RunSource;
use crate::dispatch::agent_flag;
use crate::session::{Agent, SessionInfo, SessionManager, TurnEnd};

/// Whether the percent of `agent` can show room on an account that is
/// refused. EXHAUSTIVE on purpose: a new agent does not compile until it has
/// an answer.
fn can_hide_a_refusal(agent: Agent) -> bool {
    match agent {
        Agent::Grok => true,
        Agent::Antigravity
        | Agent::Claude
        | Agent::Codex
        | Agent::Copilot
        | Agent::Kimi
        | Agent::OpenCode => false,
    }
}

/// The newest refused call and the newest turn that worked, in the consoles
/// of one agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Calls {
    pub(crate) refused_at: Option<Timestamp>,
    pub(crate) worked_at: Option<Timestamp>,
}

impl Calls {
    fn of(agent: Agent, sessions: &[SessionInfo], ends: &[TurnEnd]) -> Self {
        let own = || {
            sessions
                .iter()
                .filter(move |s| s.agent == agent_flag(agent))
        };
        let refused = own().filter_map(|s| {
            let state = s.agent_state.as_ref()?;
            (state.stopped == Some(Stopped::Limit)).then(|| instant(&state.since))?
        });
        let worked = ends
            .iter()
            .filter(|end| own().any(|s| s.id == end.id))
            .filter_map(|end| instant(&end.since));
        Self {
            refused_at: refused.max(),
            worked_at: worked.max(),
        }
    }

    /// The refusal that holds, with `known` the one kept so far. A refusal
    /// before `window_from` was of another window.
    pub(crate) fn refusal_after(
        self,
        known: Option<Timestamp>,
        window_from: Option<Timestamp>,
    ) -> Option<Timestamp> {
        let fresh = self
            .refused_at
            .filter(|at| window_from.is_none_or(|from| *at >= from));
        known
            .max(fresh)
            .filter(|at| self.worked_at.is_none_or(|worked| worked < *at))
    }
}

fn instant(text: &str) -> Option<Timestamp> {
    Some(ralphy_time::parse_rfc3339(text).ok()?.0)
}

/// Keep what the consoles show now of each agent whose percent can hide it.
pub(crate) fn look(state: &QuotaState, sessions: &SessionManager) {
    let (list, ends) = (sessions.list(), sessions.turn_ends());
    for agent in Agent::ALL.into_iter().filter(|a| can_hide_a_refusal(*a)) {
        state.see_calls(agent, Calls::of(agent, &list, &ends));
    }
}

/// Whether a run of `agent` waits now for the end of a usage limit. A run with
/// two agents does not say which one was refused, so it does not count.
pub(crate) fn a_run_waits(agent: &str, live: &[RunSource]) -> bool {
    Agent::from_query(agent).is_some_and(can_hide_a_refusal)
        && live.iter().any(|run| {
            let run = &run.snapshot;
            run.phase.sleep.is_some() && run.plan_agent == agent && run.exec_agent == agent
        })
}

#[cfg(test)]
mod tests;
