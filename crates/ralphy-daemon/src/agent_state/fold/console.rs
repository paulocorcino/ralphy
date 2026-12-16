//! The daemon's own part of the fold: the operator's input, and the model
//! and tool of the lead. A run has neither, so the adapter's copy has none.

use super::{Fold, MapFn, Observed, Shown, Signal, State, StatusLine, WaitKind};

/// The detail of a permission `waiting` that the operator's input ended.
pub const APPROVED: &str = "approved, the tool runs";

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
                self.model.clone_from(&line.model);
            }
            self.tool = next_tool(self.tool.take(), line, map(line).as_ref());
        }
        observed
    }

    /// The model the lead named last.
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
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

    /// The tool the lead runs now.
    pub fn tool(&self) -> Option<&str> {
        self.tool.as_deref()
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
            | Signal::Interrupt,
        ) => None,
    }
}
