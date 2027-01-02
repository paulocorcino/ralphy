use serde_json::Value;

use super::reset_line;
use crate::cli::HookVendor;
use crate::hook::{status_line, status_reply};

/// Payloads recorded in real consoles, the line of each, and the state after
/// it. The daemon folds the same lines.
const RECORDED: &str =
    include_str!("../../../../ralphy-daemon/tests/fixtures/grok_agent_state.json");

#[test]
fn each_recorded_payload_gives_its_line() {
    let rows: Vec<Value> = serde_json::from_str(RECORDED).expect("the fixture");
    for row in &rows {
        for step in row["steps"].as_array().expect("steps") {
            let line = status_line(HookVendor::Grok, &step["payload"].to_string(), "t");
            let mut line: Value = serde_json::from_str(&line).expect("a line");
            let fields = line.as_object_mut().expect("an object");
            fields.retain(|_, value| !value.is_null());
            assert_eq!(line, step["line"], "{}", row["why"]);
        }
    }
}

/// An answer on stdout could block the tool.
#[test]
fn the_status_hook_answers_nothing_to_grok_build() {
    assert_eq!(status_reply(HookVendor::Grok), "");
}

#[test]
fn a_busy_server_is_not_a_usage_limit() {
    let payload = r#"{"hook_event_name":"StopFailure","session_id":"s","error":"rate_limit",
        "errorDetails":"[unavailable] 529 The server is overloaded"}"#;
    let line: Value =
        serde_json::from_str(&status_line(HookVendor::Grok, payload, "t")).expect("a line");
    assert_eq!(line["failure"], "error");
}

#[test]
fn a_limit_gives_a_second_line_with_the_reset() {
    let reset = || {
        let text = "2027-01-08T16:27:39Z".to_owned();
        let at = ralphy_time::parse_rfc3339(&text).ok().map(|(at, _)| at);
        Some(ralphy_core::ResetAt { text, at })
    };
    let limit = r#"{"event":"StopFailure","session_id":"s","failure":"limit","ts":"t"}"#;
    let line = reset_line(limit, reset).expect("a second line");
    let line: Value = serde_json::from_str(&line).expect("JSON");
    assert_eq!(line["event"], "LimitReset");
    assert_eq!(line["resets_at"], "2027-01-08T16:27:39Z");

    let stop = r#"{"event":"Stop","session_id":"s","ts":"t"}"#;
    assert_eq!(
        reset_line(stop, || panic!("no read for a turn that ended")),
        None
    );
}
