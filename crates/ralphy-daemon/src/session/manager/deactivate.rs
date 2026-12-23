//! Deactivate: end a console's processes and keep its conversation (ADR-0083
//! amendment 2026-12-20, D1, D19, D23).

use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{evict_all, notify, SessionManager};
use crate::session::{Agent, EndReason, SessionId, SessionInfo};

/// Whether the operator can deactivate a console now. A console that has
/// none (a free console, a console with no desk record) offers no Deactivate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "offer", rename_all = "snake_case")]
pub enum Deactivation {
    /// It can be deactivated. Each reason in `ask` makes the page ask first.
    Ready {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ask: Vec<AskFirst>,
    },
    /// It cannot be deactivated now.
    Blocked { why: Blocked },
}

/// Why the page asks before a deactivation: what the operator may lose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskFirst {
    /// The conversation cannot continue, so it ends: its agent cannot (D7, as
    /// changed by the second amendment of 2026-12-22), or it got no prompt yet.
    ConversationEnds,
    /// The agent is in a turn.
    Working,
    /// The agent waits for an answer.
    Waiting,
    /// The console runs work processes, which end with it.
    WorkProcesses,
    /// The state of the agent is not known.
    UnknownState,
}

/// Why a console cannot be deactivated now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocked {
    /// Its agent cannot continue a conversation after its process ends. Only
    /// a daemon from before the second amendment of 2026-12-22 sends it; this
    /// one asks first with [`AskFirst::ConversationEnds`].
    CannotContinue,
    /// The console has not drawn its first output yet.
    Starting,
}

/// What a deactivation of `info` would be, for a console that has `started`
/// and whose conversation `continues` after it.
pub(super) fn deactivation(
    info: &SessionInfo,
    started: bool,
    continues: bool,
) -> Option<Deactivation> {
    if info.kind != "agent" || info.record.is_none() {
        return None;
    }
    Some(if started {
        Deactivation::Ready {
            ask: ask_first(info, continues),
        }
    } else {
        Deactivation::Blocked {
            why: Blocked::Starting,
        }
    })
}

/// The reasons to ask before `info` is deactivated.
fn ask_first(info: &SessionInfo, continues: bool) -> Vec<AskFirst> {
    let state = info.agent_state.as_ref().and_then(|s| s.state.as_deref());
    let mut ask = Vec::new();
    if !(continues && Agent::from_query(&info.agent).is_some_and(Agent::can_continue)) {
        ask.push(AskFirst::ConversationEnds);
    }
    match state {
        Some("working") => ask.push(AskFirst::Working),
        Some("waiting") => ask.push(AskFirst::Waiting),
        Some("done") => {}
        Some(_) | None => ask.push(AskFirst::UnknownState),
    }
    if info
        .processes
        .as_ref()
        .and_then(|p| p.work)
        .is_some_and(|n| n > 0)
    {
        ask.push(AskFirst::WorkProcesses);
    }
    ask
}

/// Why a deactivation did not happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeactivateError {
    /// No live session has this id.
    Unknown,
    /// The console offers no Deactivate.
    NotOffered,
    /// The console is Always on: it must keep running.
    AlwaysOn,
    /// The console cannot be deactivated now.
    Blocked(Blocked),
}

/// How long a deactivation waits for the console's processes to end.
const END_WAIT: Duration = Duration::from_secs(5);

impl SessionManager {
    /// Save the screen of the console `id`, end its processes and keep its
    /// entry, with its conversation, in the custody record. The desk record
    /// is held for the whole operation, so no launch for it runs meanwhile.
    /// `always_on` says whether a desk record is Always on. Returns how many
    /// of its processes still ran when the wait for their end ran out.
    pub async fn deactivate(
        self: &Arc<Self>,
        id: SessionId,
        always_on: impl FnOnce(&str) -> bool,
    ) -> Result<usize, DeactivateError> {
        let info = self.get(id).ok_or(DeactivateError::Unknown)?;
        let record = info.record.clone().ok_or(DeactivateError::NotOffered)?;
        match info.deactivation {
            Some(Deactivation::Ready { .. }) => {}
            Some(Deactivation::Blocked { why }) => return Err(DeactivateError::Blocked(why)),
            None => return Err(DeactivateError::NotOffered),
        }
        if always_on(&record) {
            return Err(DeactivateError::AlwaysOn);
        }
        let claim = self.claim_record(&record).await;
        if claim.live() != Some(id) {
            return Err(DeactivateError::Unknown);
        }
        self.save_screen_of(id);
        let sess = {
            let mut map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let sess = map.remove(&id).ok_or(DeactivateError::Unknown)?;
            evict_all(&sess, EndReason::ChildExited);
            sess
        };
        sess.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
        self.custody.record_end(id);
        notify(&self.changes);
        tracing::info!(record, "deactivated a console");
        let left = wait_until_empty(&sess.session).await;
        drop(claim);
        if left > 0 {
            tracing::warn!(record, left, "processes of a deactivated console still run");
        }
        Ok(left)
    }
}

/// The members of `session` that still run when they all ended or the wait
/// ended; 0 for a console with no container.
async fn wait_until_empty(session: &std::sync::Mutex<crate::session::Session>) -> usize {
    let deadline = Instant::now() + END_WAIT;
    loop {
        let members = session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .members()
            .map_or(0, |m| m.len());
        if members == 0 || Instant::now() >= deadline {
            return members;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_state::AgentState;

    fn console(kind: &str, agent: &str, record: Option<&str>) -> SessionInfo {
        SessionInfo {
            id: 1,
            repo: "owner/r".to_owned(),
            agent: agent.to_owned(),
            kind: kind.to_owned(),
            started_at: 0,
            environment: None,
            name: None,
            checkout: None,
            record: record.map(str::to_owned),
            agent_state: None,
            processes: None,
            deactivation: None,
        }
    }

    fn in_state(state: Option<&str>) -> SessionInfo {
        let mut info = console("agent", "claude", Some("rec-1"));
        info.agent_state = state.map(|s| AgentState {
            state: Some(s.to_owned()),
            ..AgentState::silent(String::new(), std::time::SystemTime::UNIX_EPOCH)
        });
        info
    }

    #[test]
    fn only_an_agent_console_of_a_desk_record_offers_deactivate() {
        let hidden = [
            console("console", "claude", Some("rec-1")),
            console("agent", "claude", None),
        ];
        for info in hidden {
            assert_eq!(deactivation(&info, true, true), None, "{info:?}");
        }
    }

    /// An agent that cannot continue, or one that got no prompt yet, offers
    /// Deactivate too, and asks first because its conversation ends.
    #[test]
    fn a_conversation_that_cannot_continue_asks_first() {
        let mut copilot = in_state(Some("done"));
        copilot.agent = "copilot".to_owned();
        let ends = Deactivation::Ready {
            ask: vec![AskFirst::ConversationEnds],
        };
        assert_eq!(deactivation(&copilot, true, true), Some(ends.clone()));
        let no_prompt = in_state(Some("done"));
        assert_eq!(deactivation(&no_prompt, true, false), Some(ends));
    }

    #[test]
    fn a_claude_console_waits_for_its_start() {
        let info = in_state(Some("done"));
        let starting = Deactivation::Blocked {
            why: Blocked::Starting,
        };
        assert_eq!(deactivation(&info, false, true), Some(starting));
        let ready = Deactivation::Ready { ask: Vec::new() };
        assert_eq!(deactivation(&info, true, true), Some(ready));
    }

    #[test]
    fn the_page_asks_first_when_something_may_be_lost() {
        let rows = [
            (Some("done"), vec![]),
            (Some("working"), vec![AskFirst::Working]),
            (Some("waiting"), vec![AskFirst::Waiting]),
            (Some("unknown"), vec![AskFirst::UnknownState]),
            (None, vec![AskFirst::UnknownState]),
        ];
        for (state, want) in rows {
            assert_eq!(ask_first(&in_state(state), true), want, "{state:?}");
        }
        let mut busy = in_state(Some("done"));
        let summary = serde_json::json!({
            "mode": "job", "count": 2, "complete": true, "per_process": true,
            "work": 1, "read_at": 1,
        });
        let summary = serde_json::from_value(summary).expect("a process summary");
        busy.processes = Some(summary);
        assert_eq!(ask_first(&busy, true), [AskFirst::WorkProcesses]);
    }
}
