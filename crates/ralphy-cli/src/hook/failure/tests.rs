use super::super::status_line;
use super::*;

fn line(vendor: HookVendor, payload: &Value) -> Value {
    serde_json::from_str(&status_line(vendor, &payload.to_string(), "t")).unwrap()
}

/// The payload codex-cli 0.179.0 sent on 2026-12-20, at a real usage limit.
#[test]
fn a_codex_request_at_the_limit_gives_the_limit_and_its_reset() {
    let payload = serde_json::json!({
        "hook_event_name": "PostModelRequest", "session_id": "s1", "kind": "sampling",
        "attempt_number": 1, "status": "failed",
        "error": "You\u{2019}ve hit your usage limit. Upgrade to Pro \
            (https://chatgpt.com/explore/pro), visit https://chatgpt.com/settings/usage \
            to purchase more credits or try again at 5:07 PM.",
    });
    let got = line(HookVendor::Codex, &payload);
    assert_eq!(got["failure"], "limit");
    let at: jiff::Timestamp = got["resets_at"].as_str().unwrap().parse().unwrap();
    let local = at.to_zoned_datetime(jiff::tz::TimeZone::system());
    assert_eq!((local.hour(), local.minute()), (17, 7));
    assert!(!got.to_string().contains("chatgpt.com"), "{got}");
}

#[test]
fn another_codex_request_result_is_not_a_limit() {
    let result = |status: &str, error: Option<&str>| {
        let payload = serde_json::json!({
            "hook_event_name": "PostModelRequest", "status": status, "error": error,
        });
        line(HookVendor::Codex, &payload)
    };
    assert!(result("completed", None).get("failure").is_none());
    assert_eq!(result("failed", Some("stream closed"))["failure"], "error");
}

#[test]
fn a_claude_stop_failure_gives_its_kind_and_reset() {
    let failed = |error: &str, message: &str| {
        let payload = serde_json::json!({
            "hook_event_name": "StopFailure", "error": error,
            "last_assistant_message": message,
        });
        line(HookVendor::Claude, &payload)
    };
    let limit = failed(
        "rate_limit",
        "You've hit your weekly limit \u{b7} resets 12pm (America/Bahia)",
    );
    assert_eq!(limit["failure"], "limit");
    let at: jiff::Timestamp = limit["resets_at"].as_str().unwrap().parse().unwrap();
    // The hour is read in the machine's zone, not the zone the text names.
    let local = at.to_zoned_datetime(jiff::tz::TimeZone::system());
    assert_eq!((local.hour(), local.minute()), (12, 0));
    let no_reset = failed("rate_limit", "429 Too Many Requests");
    assert_eq!(no_reset["failure"], "limit");
    assert!(no_reset.get("resets_at").is_none(), "{no_reset}");
    let error = failed("server_error", "API Error: 529 Overloaded");
    assert_eq!(error["failure"], "error");
    assert!(!error.to_string().contains("529"), "{error}");
}

#[test]
fn an_agy_stop_on_an_error_gives_its_kind_and_reset() {
    let stop = |reason: &str, error: Option<&str>| {
        let payload = serde_json::json!({
            "hookEventName": "Stop", "conversationId": "c1", "fullyIdle": true,
            "terminationReason": reason, "error": error,
        });
        line(HookVendor::Antigravity, &payload)
    };
    let limit = stop(
        "ERROR",
        Some("Individual quota reached. Resets in 4h41m14s."),
    );
    assert_eq!(limit["failure"], "limit");
    let at: jiff::Timestamp = limit["resets_at"].as_str().unwrap().parse().unwrap();
    let wait = at.duration_since(jiff::Timestamp::now()).as_secs();
    assert!(
        (4 * 3600 + 41 * 60..=4 * 3600 + 41 * 60 + 14).contains(&wait),
        "{wait}"
    );
    assert_eq!(stop("ERROR", None)["failure"], "error");
    assert!(stop("NO_TOOL_CALL", None).get("failure").is_none());
}

/// Payloads of Kimi Code 0.29.0. The 403 text is of a real limit; the 429 is
/// what a local provider gave after the last retry.
#[test]
fn a_kimi_stop_failure_gives_its_kind() {
    let failed = |kind: &str, message: &str| {
        let payload = serde_json::json!({
            "hook_event_name": "StopFailure", "session_id": "s1",
            "error_type": kind, "error_message": message,
        });
        line(HookVendor::Kimi, &payload)["failure"].clone()
    };
    let spent = "403 You've reached your usage limit for this billing cycle.";
    assert_eq!(failed("APIStatusError", spent), "limit");
    assert_eq!(
        failed("APIProviderRateLimitError", "429 Too many requests"),
        "limit"
    );
    assert_eq!(failed("APIStatusError", "400 bad request"), "error");
}

#[test]
fn a_kimi_line_names_the_tool_call() {
    let payload = serde_json::json!({
        "hook_event_name": "PreToolUse", "session_id": "s1",
        "tool_name": "AskUserQuestion", "tool_call_id": "call_1",
        "tool_input": {"questions": [{"question": "Red or blue?"}]},
    });
    let line = line(HookVendor::Kimi, &payload);
    assert_eq!(line["tool_use_id"], "call_1");
    assert_eq!(line["question"], "Red or blue?");
}

/// The payload Copilot CLI 1.0.129 sent on 2026-12-20, at a real limit.
#[test]
fn a_copilot_error_at_the_limit_gives_the_limit() {
    let error = |context: &str, message: &str| {
        let payload = serde_json::json!({
            "hook_event_name": "ErrorOccurred", "session_id": "s1",
            "error": {"message": message, "name": "Error"},
            "error_context": context, "recoverable": true,
        });
        line(HookVendor::Copilot, &payload).get("failure").cloned()
    };
    let spent = r#"{"code":"quota_exceeded","type":"websocket_error","#.to_owned()
        + r#""message":"You have exceeded your monthly quota"}"#;
    assert_eq!(error("model_call", &spent), Some("limit".into()));
    assert_eq!(error("model_call", "socket closed"), None);
    assert_eq!(error("tool_call", &spent), None);
}
