//! The Kimi Code map: one line of `ralphy hook status kimi` in, one fold signal
//! out (ADR-0085 D4, F6). Only the daemon folds these lines, so there is no
//! adapter copy. The events and their order were measured on Kimi Code 0.29.0.

use super::fold::{Signal, StatusLine, WaitKind};

/// The tool Kimi asks the operator a question with.
const QUESTION_TOOL: &str = "AskUserQuestion";

/// The start of the names of the tools that run subagents: `Agent` and
/// `AgentSwarm`.
const AGENT_TOOLS: &str = "Agent";

/// The Kimi map. `PermissionRequest` comes only when a human is asked: none
/// came with `--yolo`.
pub(super) fn kimi_signal(line: &StatusLine) -> Option<Signal> {
    let tool = line.tool_name.as_deref();
    let tool_use_id = || line.tool_use_id.clone();
    let signal = match line.event.as_str() {
        "SessionStart" => Signal::SessionBoundary,
        "UserPromptSubmit" => Signal::TurnStart,
        "PreToolUse" if tool == Some(QUESTION_TOOL) => Signal::Wait {
            kind: WaitKind::Question,
            tool_use_id: tool_use_id(),
            detail: detail(QUESTION_TOOL, line.question.as_deref()),
        },
        "PreToolUse" => Signal::Work,
        "PermissionRequest" => Signal::Wait {
            kind: WaitKind::Permission,
            tool_use_id: tool_use_id(),
            detail: detail("permission", tool),
        },
        "PermissionResult" | "PostToolUse" | "PostToolUseFailure" => Signal::WaitEnd {
            tool_use_id: tool_use_id(),
        },
        "Stop" => Signal::TurnEnd,
        "StopFailure" if line.failure.as_deref() == Some("limit") => Signal::LimitReached,
        "StopFailure" => Signal::TurnFailed,
        "Interrupt" => Signal::Interrupt,
        _ => return None,
    };
    Some(signal)
}

/// `head`, with `what` when the line names it.
fn detail(head: &str, what: Option<&str>) -> String {
    match what.map(str::trim) {
        Some(what) if !what.is_empty() => format!("{head}: {what}"),
        _ => head.to_owned(),
    }
}

/// The calls of the subagent tools that run now. A subagent's `Stop` has the
/// session id of the lead and nothing that names the subagent, but the lead
/// cannot end its turn while such a call runs.
#[derive(Debug, Default)]
pub(super) struct AgentCalls(Vec<String>);

impl AgentCalls {
    /// Read `line`, and say whether it ends the turn of a subagent.
    pub(super) fn ends_a_subagent(&mut self, line: &StatusLine) -> bool {
        let is_agent_tool = matches!(&line.tool_name, Some(t) if t.starts_with(AGENT_TOOLS));
        let agent_call = line.tool_use_id.as_ref().filter(|_| is_agent_tool);
        match (line.event.as_str(), agent_call) {
            ("PreToolUse", Some(id)) => self.0.push(id.clone()),
            ("PostToolUse" | "PostToolUseFailure", Some(id)) => self.0.retain(|open| open != id),
            ("SessionStart" | "UserPromptSubmit" | "Interrupt", _) => self.0.clear(),
            _ => {}
        }
        matches!(line.event.as_str(), "Stop" | "StopFailure") && !self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::super::fold::Fold;
    use super::super::HookVendor;

    /// The shown states of `lines`, each one an event and its other fields.
    fn states(lines: &[(&str, &str)]) -> Vec<String> {
        let mut fold = Fold::default();
        let lines: Vec<String> = lines
            .iter()
            .map(|(event, more)| format!(r#"{{"event":"{event}","session_id":"s"{more}}}"#))
            .collect();
        HookVendor::Kimi
            .fold_lines(&mut fold, &lines, SystemTime::UNIX_EPOCH)
            .transitions
            .into_iter()
            .map(|t| match (t.detail, t.cause) {
                (Some(detail), _) => format!("{} {detail}", t.state),
                (None, Some(cause)) => format!("{} {}", t.state, cause.as_str()),
                (None, None) => t.state.to_owned(),
            })
            .collect()
    }

    const BASH: &str = r#","tool_name":"Bash","tool_use_id":"call_1""#;
    const ASK: &str =
        r#","tool_name":"AskUserQuestion","tool_use_id":"call_1","question":"Red or blue?""#;
    const AGENT: &str = r#","tool_name":"Agent","tool_use_id":"call_1""#;

    /// The wait ends at the answer, while the tool still runs.
    #[test]
    fn a_permission_waits_until_the_operator_answers() {
        let got = states(&[
            ("SessionStart", ""),
            ("UserPromptSubmit", ""),
            ("PreToolUse", BASH),
            ("PermissionRequest", BASH),
            ("PermissionResult", BASH),
        ]);
        let want = [
            "done session-boundary",
            "working",
            "waiting permission: Bash",
            "working",
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn a_question_waits_and_an_interrupt_ends_the_turn() {
        let got = states(&[
            ("UserPromptSubmit", ""),
            ("PreToolUse", ASK),
            ("PostToolUse", ASK),
            ("Interrupt", ""),
        ]);
        let want = [
            "working",
            "waiting AskUserQuestion: Red or blue?",
            "working",
            "done interrupt",
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn a_failed_turn_says_if_a_limit_ended_it() {
        let got = states(&[
            ("UserPromptSubmit", ""),
            ("StopFailure", r#","failure":"limit""#),
            ("UserPromptSubmit", ""),
            ("StopFailure", r#","failure":"error""#),
        ]);
        assert_eq!(got, ["working", "done limit", "working", "done error"]);
    }

    /// The order of a real subagent: its `Stop` comes before the tool ends.
    #[test]
    fn the_stop_of_a_subagent_does_not_end_the_leads_turn() {
        let got = states(&[
            ("UserPromptSubmit", ""),
            ("PreToolUse", AGENT),
            ("Stop", ""),
            ("PostToolUse", AGENT),
            ("Stop", ""),
        ]);
        assert_eq!(got, ["working", "done turn-end"]);
        let stopped = states(&[
            ("UserPromptSubmit", ""),
            ("PreToolUse", AGENT),
            ("Interrupt", ""),
            ("UserPromptSubmit", ""),
            ("Stop", ""),
        ]);
        assert_eq!(stopped.last().map(String::as_str), Some("done turn-end"));
    }

    /// A subagent that fails does not end the lead's turn either.
    #[test]
    fn the_failure_of_a_subagent_does_not_end_the_leads_turn() {
        let got = states(&[
            ("UserPromptSubmit", ""),
            ("PreToolUse", AGENT),
            ("StopFailure", r#","failure":"limit""#),
            ("PostToolUseFailure", AGENT),
            ("Stop", ""),
        ]);
        assert_eq!(got, ["working", "done turn-end"]);
    }

    /// Only a subagent tool holds the turn: a `Stop` while another tool is
    /// open is the lead's.
    #[test]
    fn a_stop_while_another_tool_runs_ends_the_turn() {
        let got = states(&[("UserPromptSubmit", ""), ("PreToolUse", BASH), ("Stop", "")]);
        assert_eq!(got, ["working", "done turn-end"]);
    }

    /// Kimi 0.29.0 asks no permission for `Agent`; if a later Kimi does and the
    /// operator says no, the tool fails and the call closes.
    #[test]
    fn a_denied_subagent_call_does_not_hold_the_turn() {
        let got = states(&[
            ("UserPromptSubmit", ""),
            ("PreToolUse", AGENT),
            ("PermissionRequest", AGENT),
            ("PermissionResult", AGENT),
            ("PostToolUseFailure", AGENT),
            ("Stop", ""),
        ]);
        assert_eq!(got.last().map(String::as_str), Some("done turn-end"));
    }
}
