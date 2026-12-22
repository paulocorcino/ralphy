use super::*;
use ralphy_core::quota::LockReason;
use serde_json::{json, Value};

const MARKER: &str = "quota-secret-marker";

const RECORDED: &str = include_str!("../../tests/fixtures/usage_reply.json");

fn now() -> Timestamp {
    "2026-12-12T12:00:00Z"
        .parse()
        .expect("the test writes a valid time")
}

/// A safe reply with `result` as its text: marked local, no turn, token or cost.
fn reply(result: &str) -> Value {
    json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "num_turns": 0,
        "total_cost_usd": 0,
        "usage": {
            "input_tokens": 0,
            "output_tokens": 0,
            "cache_creation_input_tokens": 0,
            "cache_read_input_tokens": 0,
        },
        "session_id": MARKER,
        "uuid": MARKER,
        "credential_expires_at": MARKER,
        "local_command": "usage",
        "result": result,
    })
}

const WEEKLY_TEXT: &str = concat!(
    "You are currently using your subscription to power your Claude Code usage\n\n",
    "Current week (all models): 30% used \u{b7} day 2 of 7 \u{b7} ",
    "resets Dec 17, 12pm (America/New_York)\n",
    "Current week (Fable): 55% used \u{b7} resets Dec 18, 9:30am (America/New_York)\n",
);

fn read(reply: &Value) -> Result<QuotaReading, QuotaFailure> {
    reading_from_reply(&reply.to_string(), now())
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("the test writes a valid time")
}

#[test]
fn every_unsafe_claude_reply_locks_the_read_out() {
    let safe = reply(WEEKLY_TEXT);
    let with = |pointer: &str, value: Value| {
        let mut changed = safe.clone();
        *changed
            .pointer_mut(pointer)
            .expect("the safe reply has the field") = value;
        changed.to_string()
    };
    // (case, reply text, lock reason)
    let rows = [
        (
            "not marked local",
            with("/local_command", json!("prompt")),
            LockReason::NotLocal,
        ),
        ("a turn", with("/num_turns", json!(1)), LockReason::Spent),
        (
            "a token",
            with("/usage/output_tokens", json!(12)),
            LockReason::Spent,
        ),
        (
            "a cost",
            with("/total_cost_usd", json!(0.0066)),
            LockReason::Spent,
        ),
    ];
    for (case, text, reason) in rows {
        let got = reading_from_reply(&text, now());
        assert_eq!(got, Err(QuotaFailure::Locked(reason)), "{case}");
    }
    assert!(read(&safe).is_ok(), "the safe reply is read");
}

#[test]
fn a_claude_reply_that_cannot_be_read_fails_without_a_lock() {
    let unreadable = [
        format!("not json {MARKER}"),
        reply("You are using your subscription.").to_string(),
        reply("Current week (all models): many used").to_string(),
    ];
    for text in unreadable {
        let got = reading_from_reply(&text, now());
        assert_eq!(got, Err(QuotaFailure::Unreadable), "{text}");
    }
}

#[test]
fn the_claude_reading_keeps_only_the_limit_lines() {
    let text =
        format!("{WEEKLY_TEXT}\n{MARKER} C:/Users/{MARKER}/project\n  {MARKER}: 42 sessions\n");
    let mut safe = reply(&text);
    safe["modelUsage"] = json!({MARKER: {"costUSD": 0}});
    let reading = read(&safe).expect("the reply is read");
    assert!(!format!("{reading:?}").contains(MARKER), "{reading:?}");

    let mut failures = vec![
        reading_from_reply(&format!("{{\"result\": \"{MARKER}\""), now()),
        read(&reply(&format!("Current week ({MARKER}): {MARKER}% used"))),
    ];
    for pointer in ["/local_command", "/num_turns"] {
        let mut unsafe_reply = safe.clone();
        *unsafe_reply.pointer_mut(pointer).expect("the field exists") = json!(MARKER);
        failures.push(read(&unsafe_reply));
    }
    for failure in failures {
        let err = failure.expect_err("the reply locks the read-out");
        assert!(!err.to_string().contains(MARKER), "{err}");
        assert!(!format!("{err:?}").contains(MARKER), "{err:?}");
    }
}

#[test]
fn the_claude_reading_keeps_every_weekly_limit() {
    let reading = read(&reply(WEEKLY_TEXT)).expect("the reply is read");
    let weekly = |group: &str, used_percent: f64, resets_at: &str| QuotaLimit {
        group: Some(group.to_owned()),
        window: QuotaWindow::Weekly,
        minutes: Some(WEEK_MINUTES),
        used_percent,
        resets_at: Some(at(resets_at)),
    };
    assert_eq!(
        reading.limits,
        [
            weekly("all models", 30.0, "2026-12-17T17:00:00Z"),
            weekly("Fable", 55.0, "2026-12-18T14:30:00Z"),
        ]
    );
}

#[test]
fn a_reset_date_before_the_read_is_in_the_next_year() {
    let text = "Current week (all models): 5% used \u{b7} resets Jan 2, 12am (UTC)";
    let reading = read(&reply(text)).expect("the reply is read");
    let resets: Vec<_> = reading.limits.iter().map(|l| l.resets_at).collect();
    assert_eq!(resets, [Some(at("2027-01-02T00:00:00Z"))]);
}

#[test]
fn the_recorded_claude_reply_parses() {
    let reading = reading_from_reply(RECORDED, now()).expect("the recorded reply is read");
    let weekly = reading
        .limits
        .iter()
        .filter(|l| l.window == QuotaWindow::Weekly)
        .count();
    assert!(weekly >= 1, "{reading:?}");
    let resets: Vec<_> = reading.limits.iter().map(|l| l.resets_at).collect();
    assert_eq!(resets[0], Some(at("2026-12-17T12:00:00Z")), "{reading:?}");
    assert!(!format!("{reading:?}").contains(MARKER), "{reading:?}");
}
