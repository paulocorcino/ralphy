use std::time::SystemTime;

use serde_json::{json, Value};

use super::super::fold::Fold;
use super::super::HookVendor;

/// Payloads recorded in real consoles, the line of each, and the state after
/// it. The test of `hook status` reads the payloads of the same file.
const RECORDED: &str = include_str!("../../../tests/fixtures/grok_agent_state.json");

/// The state that `line` changes the console to, as the fixture writes it.
fn step(fold: &mut Fold, line: &Value) -> Value {
    let lines = [line.to_string()];
    let polled = HookVendor::Grok.fold_lines(fold, &lines, SystemTime::UNIX_EPOCH);
    polled.transitions.last().map_or(Value::Null, |o| {
        json!({
            "state": o.state,
            "detail": o.detail,
            "cause": o.cause.map(super::super::fold::Cause::as_str),
        })
    })
}

#[test]
fn each_recorded_line_gives_its_state() {
    let rows: Vec<Value> = serde_json::from_str(RECORDED).expect("the fixture");
    for row in &rows {
        let mut fold = Fold::new();
        for (i, want) in row["steps"].as_array().expect("steps").iter().enumerate() {
            let got = step(&mut fold, &want["line"]);
            assert_eq!(got, want["state"], "{}: step {i}", row["why"]);
        }
    }
}

/// The reset comes some seconds after the limit, and a turn that started
/// meanwhile keeps its state.
#[test]
fn the_reset_of_a_limit_comes_in_its_own_line() {
    let line = |event: &str, failure: Option<&str>, resets_at: Option<&str>| {
        let fields = (failure, resets_at);
        json!({"event": event, "session_id": "s", "failure": fields.0, "resets_at": fields.1})
    };
    let reset = line("LimitReset", None, Some("2027-01-08T16:27:39Z"));
    let mut fold = Fold::new();
    step(&mut fold, &line("UserPromptSubmit", None, None));
    step(&mut fold, &line("StopFailure", Some("limit"), None));
    assert_eq!(fold.resets_at(), None);
    assert_eq!(step(&mut fold, &reset), Value::Null);
    assert_eq!(fold.resets_at(), Some("2027-01-08T16:27:39Z"));

    step(&mut fold, &line("UserPromptSubmit", None, None));
    assert_eq!(step(&mut fold, &reset), Value::Null);
    assert_eq!(fold.resets_at(), None, "the agent works again");
}

/// An MCP server's question is the only one with no tool line before it.
#[test]
fn a_question_of_an_mcp_server_waits_until_the_tool_returns() {
    let mut fold = Fold::new();
    step(
        &mut fold,
        &json!({"event": "UserPromptSubmit", "session_id": "s"}),
    );
    let ask = json!({"event": "Notification", "session_id": "s",
        "notification_type": "elicitation_dialog"});
    assert_eq!(step(&mut fold, &ask)["state"], "waiting");
    let end = json!({"event": "PostToolUse", "session_id": "s", "tool_name": "mcp__a__b",
        "tool_use_id": "call_1"});
    assert_eq!(step(&mut fold, &end)["state"], "working");
}

/// A folder that Grok Build does not trust gives no line, and no question.
#[test]
fn a_silent_console_says_how_to_trust_the_folder() {
    let silent = super::super::CLOCK_REASON.to_owned();
    let told = HookVendor::Grok.silent_reason(silent.clone());
    assert!(told.contains("`grok --trust`"), "{told}");
    assert_eq!(HookVendor::Claude.silent_reason(silent.clone()), silent);
    let failed = "The hook command failed".to_owned();
    assert_eq!(HookVendor::Grok.silent_reason(failed.clone()), failed);
}
