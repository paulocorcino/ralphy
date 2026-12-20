//! The Copilot map and plugin: a console's Copilot loads a plugin folder with
//! the status hooks (`--plugin-dir`), and one line of `ralphy hook status
//! copilot` folds to one signal. Only the daemon folds these lines, so there
//! is no adapter copy. Measured on Copilot CLI 1.0.124: the events and the
//! payload have Claude's names.

use std::path::Path;

use serde_json::{json, Map, Value};

use super::fold::{Signal, StatusLine, WaitKind};

/// The events the plugin registers. `PreToolUse` and `PermissionRequest` are
/// left out on purpose: Copilot denies the tool when either hook fails, and
/// a state hook must never block the agent. A permission wait comes with
/// `Notification` instead.
const EVENTS: [&str; 9] = [
    "SessionStart",
    "UserPromptSubmit",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "ErrorOccurred",
];

/// The events whose payload does not name them: their handler passes `--event`.
const UNNAMED_EVENTS: [&str; 2] = ["SubagentStart", "SubagentStop"];

/// The Copilot map: one status line in, one fold signal out, or `None` for a
/// line that changes no state. Copilot sends no event when the operator
/// grants a permission or interrupts the turn, so no line maps to
/// `Interrupt`, and a wait ends at the tool's `PostToolUse`.
pub(super) fn copilot_signal(line: &StatusLine) -> Option<Signal> {
    let signal = match line.event.as_str() {
        "SessionStart" => Signal::SessionBoundary,
        "UserPromptSubmit" => Signal::TurnStart,
        "PostToolUse" | "PostToolUseFailure" => Signal::WaitEnd {
            tool_use_id: line.tool_use_id.clone(),
        },
        "Notification" => match line.notification_type.as_deref() {
            Some("permission_prompt") => Signal::Wait {
                kind: WaitKind::Permission,
                tool_use_id: None,
                detail: "permission".to_owned(),
            },
            Some("elicitation_dialog") => Signal::Wait {
                kind: WaitKind::Elicitation,
                tool_use_id: None,
                detail: "MCP question".to_owned(),
            },
            _ => return None,
        },
        "SubagentStart" => Signal::SubagentStart,
        "SubagentStop" => Signal::SubagentEnd,
        "Stop" => Signal::TurnEnd,
        // A limit sends no `Stop` (1.0.129, 2026-12-20).
        "ErrorOccurred" if line.failure.as_deref() == Some("limit") => Signal::LimitReached,
        _ => return None,
    };
    Some(signal)
}

/// The files of the plugin folder, by name: `plugin.json` and the
/// `hooks.json` it names, each hook running `exe` with `hook status copilot`.
pub(super) fn plugin_files(exe: &Path) -> [(&'static str, String); 2] {
    let plugin = json!({
        "name": "ralphy-agent-state",
        "version": "1.0.0",
        "description": "Tells Ralphy when the agent works and when it waits.",
        "hooks": "hooks.json",
    });
    let text = exe.to_string_lossy();
    let handler = |event: &str| {
        let args = if UNNAMED_EVENTS.contains(&event) {
            format!("hook status copilot --event {event}")
        } else {
            "hook status copilot".to_owned()
        };
        json!([{
            "type": "command",
            "bash": format!("{} {args}", sh_quoted(&text)),
            "powershell": format!("& {} {args}", ps_quoted(&text)),
            "timeoutSec": 10,
        }])
    };
    let hooks: Map<String, Value> = EVENTS
        .iter()
        .map(|event| ((*event).to_owned(), handler(event)))
        .collect();
    let hooks = json!({ "version": 1, "hooks": hooks });
    [
        ("plugin.json", pretty(&plugin)),
        ("hooks.json", pretty(&hooks)),
    ]
}

fn pretty(value: &Value) -> String {
    let text = serde_json::to_string_pretty(value).expect("a JSON value of string keys serializes");
    format!("{text}\n")
}

/// POSIX single quotes: a `'` inside closes, escapes and reopens.
fn sh_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// PowerShell single quotes: a `'` inside is doubled.
fn ps_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::super::fold::{Fold, MapFn};
    use super::*;

    fn line(event: &str, extra: &str) -> String {
        format!(r#"{{"event":"{event}","session_id":"lead"{extra}}}"#)
    }

    /// The state after each line, folded in order.
    fn states(lines: &[String]) -> Vec<Option<&'static str>> {
        let map: MapFn = copilot_signal;
        let mut fold = Fold::default();
        lines
            .iter()
            .map(|text| {
                let parsed = StatusLine::parse(text).expect("a status line");
                fold.apply(&parsed, map).map(|o| o.state.as_str())
            })
            .collect()
    }

    /// Copilot CLI 1.0.129 at a real limit: `ErrorOccurred`, and no `Stop`.
    #[test]
    fn an_error_at_the_limit_ends_the_turn_and_another_does_not() {
        let got = states(&[
            line("UserPromptSubmit", ""),
            line("ErrorOccurred", ""),
            line("ErrorOccurred", r#","failure":"limit""#),
        ]);
        assert_eq!(got, [Some("working"), None, Some("done")]);
        let mut fold = Fold::default();
        for text in [
            line("UserPromptSubmit", ""),
            line("ErrorOccurred", r#","failure":"limit""#),
        ] {
            let parsed = StatusLine::parse(&text).expect("a status line");
            fold.apply(&parsed, copilot_signal);
        }
        assert_eq!(fold.stopped(), Some(crate::agent_state::Stopped::Limit));
        let (_, hooks) = &plugin_files(Path::new("ralphy"))[1];
        assert!(hooks.contains("\"ErrorOccurred\""), "{hooks}");
    }

    #[test]
    fn a_prompt_works_and_a_stop_ends_the_turn() {
        let got = states(&[
            line("SessionStart", ""),
            line("UserPromptSubmit", ""),
            line("PostToolUse", r#","tool_use_id":"t1""#),
            line("Stop", ""),
        ]);
        assert_eq!(got, [Some("done"), Some("working"), None, Some("done")]);
    }

    #[test]
    fn a_permission_prompt_waits_until_the_tool_returns() {
        let got = states(&[
            line("SessionStart", ""),
            line("UserPromptSubmit", ""),
            line(
                "Notification",
                r#","notification_type":"permission_prompt""#,
            ),
            line("PostToolUse", r#","tool_use_id":"t1""#),
        ]);
        assert_eq!(
            got,
            [
                Some("done"),
                Some("working"),
                Some("waiting"),
                Some("working")
            ]
        );
    }

    #[test]
    fn a_subagent_stop_does_not_end_the_lead_turn() {
        let got = states(&[
            line("SessionStart", ""),
            line("UserPromptSubmit", ""),
            r#"{"event":"Stop","session_id":"sub"}"#.to_owned(),
        ]);
        assert_eq!(got, [Some("done"), Some("working"), None]);
    }

    /// A Copilot lead `Stop` while a subagent runs, then the subagent's end.
    #[test]
    fn a_background_subagent_keeps_the_copilot_lead_working() {
        let sub =
            |event: &str| format!(r#"{{"event":"{event}","session_id":"lead","agent_id":"a1"}}"#);
        let got = states(&[
            line("SessionStart", ""),
            line("UserPromptSubmit", ""),
            sub("SubagentStart"),
            line("Stop", ""),
            sub("SubagentStop"),
        ]);
        assert_eq!(
            got,
            [
                Some("done"),
                Some("working"),
                None,
                Some("working"),
                Some("done")
            ]
        );
        let map: MapFn = copilot_signal;
        let mut fold = Fold::default();
        let mut detail = None;
        for text in [
            line("UserPromptSubmit", ""),
            sub("SubagentStart"),
            line("Stop", ""),
        ] {
            let parsed = StatusLine::parse(&text).expect("a status line");
            detail = fold.apply(&parsed, map).map(|o| o.detail);
        }
        assert_eq!(detail, Some(Some("1 subagent".to_owned())));
    }

    /// A subagent's own `Stop` carries its `agent_id`: it ends neither the
    /// lead's turn nor the subagent.
    #[test]
    fn a_copilot_subagent_own_stop_does_not_end_it() {
        let sub =
            |event: &str| format!(r#"{{"event":"{event}","session_id":"lead","agent_id":"a1"}}"#);
        let got = states(&[
            line("UserPromptSubmit", ""),
            sub("SubagentStart"),
            sub("Stop"),
            line("Stop", ""),
            sub("Stop"),
        ]);
        assert_eq!(got, [Some("working"), None, None, Some("working"), None]);
    }

    #[test]
    fn the_copilot_plugin_names_the_subagent_events() {
        let [_, (_, hooks)] = plugin_files(Path::new("C:/it's/ralphy.exe"));
        let hooks: Value = serde_json::from_str(&hooks).unwrap();
        for event in ["SubagentStart", "SubagentStop"] {
            let handler = &hooks["hooks"][event][0];
            let want = format!("hook status copilot --event {event}");
            assert_eq!(handler["bash"], format!(r"'C:/it'\''s/ralphy.exe' {want}"));
            assert_eq!(
                handler["powershell"],
                format!("& 'C:/it''s/ralphy.exe' {want}")
            );
        }
    }

    #[test]
    fn the_plugin_registers_no_hook_that_can_deny_a_tool() {
        let [(_, plugin), (name, hooks)] = plugin_files(Path::new("C:/it's/ralphy.exe"));
        let plugin: Value = serde_json::from_str(&plugin).unwrap();
        assert_eq!(plugin["hooks"], name);
        let hooks: Value = serde_json::from_str(&hooks).unwrap();
        let events: Vec<&str> = hooks["hooks"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert!(!events.contains(&"PreToolUse") && !events.contains(&"PermissionRequest"));
        let stop = &hooks["hooks"]["Stop"][0];
        assert_eq!(
            stop["powershell"],
            "& 'C:/it''s/ralphy.exe' hook status copilot"
        );
        assert_eq!(stop["bash"], r"'C:/it'\''s/ralphy.exe' hook status copilot");
    }
}
