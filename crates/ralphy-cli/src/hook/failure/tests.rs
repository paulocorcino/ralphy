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
    assert!(limit["resets_at"].is_string(), "{limit}");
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
    assert!(limit["resets_at"].is_string(), "{limit}");
    assert_eq!(stop("ERROR", None)["failure"], "error");
    assert!(stop("NO_TOOL_CALL", None).get("failure").is_none());
}
