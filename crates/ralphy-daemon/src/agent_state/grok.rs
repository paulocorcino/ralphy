//! The Grok Build map: one line of `ralphy hook status grok` in, one fold signal
//! out (ADR-0114 D13). Only the daemon folds these lines, so there is no
//! adapter copy. Measured with Grok Build 2.0.31.

use super::fold::{Signal, StatusLine, WaitKind};

mod open_sessions;
pub(crate) use open_sessions::{OpenSessions, OUTSIDE_REASON};

/// The line that gives the reset of a usage limit, some seconds after the limit.
pub(super) const LIMIT_RESET: &str = "LimitReset";

/// The reason of a console with no line. Grok Build runs no hook in a folder it
/// does not trust, and it asks only an operator who has hooks of their own
/// (measured with 2.0.31). To trust the folder is the operator's decision: it
/// also lets the hooks and the MCP servers of the repository run.
pub(super) const NOT_TRUSTED_REASON: &str = "Ralphy cannot see what this agent is doing. \
    Grok Build sends its state only from a folder that you trust. If you trust this folder, \
    close this console, run `grok --trust` in the folder one time, and open the console again.";

const QUESTION_TOOL: &str = "ask_user_question";
const QUESTION_NOTICE: &str = "elicitation_dialog";

/// The Grok Build map. A `Stop` names the background tasks that still run, and
/// the end of the last one starts a turn that ends with its own `Stop`, so the
/// events of a subagent give no signal.
pub(super) fn grok_signal(line: &StatusLine) -> Option<Signal> {
    let tool = line.tool_name.as_deref();
    let signal = match line.event.as_str() {
        "SessionStart" => Signal::SessionBoundary,
        "UserPromptSubmit" => Signal::TurnStart,
        "PreToolUse" if tool == Some(QUESTION_TOOL) => Signal::Wait {
            kind: WaitKind::Question,
            tool_use_id: line.tool_use_id.clone(),
            detail: line.question.clone().unwrap_or_else(|| "question".into()),
        },
        "PreToolUse" => Signal::Work,
        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => Signal::WaitEnd {
            tool_use_id: line.tool_use_id.clone(),
        },
        "Notification" => return notice(line.notification_type.as_deref()?),
        "Stop" => Signal::TurnEnd,
        "StopCancelled" => Signal::Interrupt,
        "StopFailure" if line.failure.as_deref() == Some("limit") => Signal::LimitReached,
        "StopFailure" => Signal::TurnFailed,
        _ => return None,
    };
    Some(signal)
}

/// The two notices that wait for the operator. Neither names its tool.
fn notice(kind: &str) -> Option<Signal> {
    let (kind, detail) = match kind {
        "permission_prompt" => (WaitKind::Permission, "permission"),
        // The question of an MCP server; it ends when the tool returns.
        QUESTION_NOTICE => (WaitKind::Question, "MCP question"),
        _ => return None,
    };
    Some(Signal::Wait {
        kind,
        tool_use_id: None,
        detail: detail.into(),
    })
}

/// What a line changes before the map reads it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Before {
    Nothing,
    /// The line must not reach the fold.
    Skip,
    /// The operator writes in this conversation now.
    Lead(Option<String>),
}

/// The conversation that got the last prompt. One window holds several, and a
/// change to one that it still holds sends no line.
#[derive(Debug, Default)]
pub(super) struct Prompted(Option<String>);

impl Prompted {
    /// Read `line`; `asks` says that a question is open.
    pub(super) fn read(&mut self, line: &StatusLine, asks: bool) -> Before {
        if line.agent_id.is_some() {
            return Before::Nothing;
        }
        match line.event.as_str() {
            "UserPromptSubmit" => {
                self.0.clone_from(&line.session_id);
                Before::Lead(line.session_id.clone())
            }
            // It runs at the same time as the first prompt, and can come after
            // it: 13 of 57 times.
            "SessionStart" if self.0.is_some() && self.0 == line.session_id => Before::Skip,
            // The second signal of the question tool, which names the question.
            "Notification"
                if asks && line.notification_type.as_deref() == Some(QUESTION_NOTICE) =>
            {
                Before::Skip
            }
            _ => Before::Nothing,
        }
    }
}

#[cfg(test)]
mod tests;
