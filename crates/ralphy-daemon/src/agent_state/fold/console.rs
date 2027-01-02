//! The daemon's own part of the fold: the operator's input, and the model
//! and tool of the lead. A run has neither, so the adapter's copy has none.

use super::{Cause, Fold, MapFn, Observed, Shown, Signal, State, StatusLine, WaitKind};
use crate::agent_state::grok::{Before, Prompted, LIMIT_RESET};
use crate::agent_state::kimi::AgentCalls;
use crate::agent_state::Stopped;

/// The detail of a permission `waiting` that the operator's input ended.
pub const APPROVED: &str = "approved, the tool runs";

/// What the lead's lines said that only a console shows.
#[derive(Debug, Default)]
pub(super) struct Said {
    model: Option<String>,
    /// The tool the lead runs now.
    tool: Option<String>,
    /// The reset of the last usage limit the lead reached.
    resets_at: Option<String>,
    /// The subagent calls that run in a Kimi console.
    agent_calls: AgentCalls,
    /// The conversation of a Grok Build console that got the last prompt.
    prompted: Prompted,
}

impl Fold {
    /// The operator wrote to the console (D7.5). Call it only for a vendor
    /// that sends no event when the operator grants a permission: an open
    /// permission `waiting` then ends here, and the state becomes `working`
    /// with the detail [`APPROVED`] until the tool's own end event. Any other
    /// state stays. Daemon only: a run has no operator input.
    pub fn operator_input(&mut self, ts: String) -> Option<Observed> {
        if self.waiting() != Some(WaitKind::Permission) {
            return None;
        }
        let shown = self.close(Shown {
            state: State::Working,
            detail: Some(APPROVED.to_owned()),
            cause: None,
            background: None,
            subagents: None,
        });
        self.current = Some(shown.clone());
        Some(Observed {
            state: shown.state,
            detail: shown.detail,
            ts,
            cause: None,
        })
    }

    /// Fold one line as [`apply`](Self::apply) does, and keep the model and
    /// the current tool the lead's line names: a tool start sets the tool,
    /// and a tool end, a turn's start or end, an interrupt and a session
    /// start clear it.
    pub fn apply_line(&mut self, line: &StatusLine, map: MapFn) -> Option<Observed> {
        let observed = self.apply(line, map);
        if self.is_lead(line) {
            if line.model.is_some() {
                self.said.model.clone_from(&line.model);
            }
            let signal = map(line);
            if signal == Some(Signal::LimitReached) || line.event == LIMIT_RESET {
                self.said.resets_at.clone_from(&line.resets_at);
            }
            self.said.tool = next_tool(self.said.tool.take(), line, signal.as_ref());
        }
        observed
    }

    /// Whether `line` ends the turn of a Kimi subagent, not the lead's.
    pub(crate) fn ends_a_subagent(&mut self, line: &StatusLine) -> bool {
        self.said.agent_calls.ends_a_subagent(line)
    }

    /// Whether a Grok Build `line` changes no state. A prompt makes its
    /// conversation the lead.
    pub(crate) fn skips_grok_line(&mut self, line: &StatusLine) -> bool {
        let asks = self.waiting() == Some(WaitKind::Question);
        match self.said.prompted.read(line, asks) {
            Before::Nothing => false,
            Before::Skip => true,
            Before::Lead(session) => {
                self.lead = session;
                false
            }
        }
    }

    /// The model the lead named last.
    pub fn model(&self) -> Option<&str> {
        self.said.model.as_deref()
    }

    /// The background tasks a `working` after the lead's turn end counts.
    pub fn background(&self) -> Option<u32> {
        self.current.as_ref()?.background
    }

    /// How many of the background tasks are subagents.
    pub fn background_subagents(&self) -> Option<u32> {
        self.current.as_ref()?.subagents
    }

    /// Only the background tasks work: the lead's turn ended and it has not
    /// acted since.
    pub fn only_background_works(&self) -> bool {
        self.shows_background() && !self.lead_acted
    }

    /// Why the lead's last turn failed, while that is what the fold shows.
    pub fn stopped(&self) -> Option<Stopped> {
        match self.current.as_ref()?.cause? {
            Cause::Limit => Some(Stopped::Limit),
            Cause::Error => Some(Stopped::Error),
            Cause::TurnEnd | Cause::SessionBoundary | Cause::Interrupt => None,
        }
    }

    /// When the usage limit the lead is stopped at resets, in UTC.
    pub fn resets_at(&self) -> Option<&str> {
        (self.stopped() == Some(Stopped::Limit)).then_some(self.said.resets_at.as_deref()?)
    }

    /// The tool the lead runs now.
    pub fn tool(&self) -> Option<&str> {
        self.said.tool.as_deref()
    }

    /// The vendor's id of the lead session. It can resume that session, so
    /// it stays inside the daemon.
    pub(crate) fn lead(&self) -> Option<&str> {
        self.lead.as_deref()
    }
}

/// The current tool after a lead's `line` that gives `signal`.
fn next_tool(tool: Option<String>, line: &StatusLine, signal: Option<&Signal>) -> Option<String> {
    match signal {
        Some(Signal::Work) => line.tool_name.clone().or(tool),
        Some(Signal::Wait { .. } | Signal::SubagentStart | Signal::SubagentEnd) | None => tool,
        Some(
            Signal::WaitEnd { .. }
            | Signal::TurnStart
            | Signal::TurnEnd
            | Signal::SessionBoundary
            | Signal::Interrupt
            | Signal::LimitReached
            | Signal::TurnFailed,
        ) => None,
    }
}
