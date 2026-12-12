use super::*;

/// The real reply of `account.getQuota` recorded on Windows.
const FIXTURE: &str = include_str!("../../tests/fixtures/get_quota_reply.json");

/// The text a test puts in the reply to prove it never comes out.
const MARKER: &str = "quota-secret-marker";

fn at(text: &str) -> Timestamp {
    ralphy_time::parse_rfc3339(text)
        .map(|(t, _)| t)
        .expect("the test time is RFC 3339")
}

fn reply_with(snapshots: &str) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":2,"result":{{"quotaSnapshots":{snapshots}}}}}"#)
}

fn groups(reading: &QuotaReading) -> Vec<(String, f64)> {
    reading
        .limits
        .iter()
        .map(|l| (l.group.clone().unwrap_or_default(), l.used_percent))
        .collect()
}

#[test]
fn copilot_keeps_only_entries_with_a_limit() {
    let reply = reply_with(
        r#"{
        "chat": {"hasQuota": true, "isUnlimitedEntitlement": false,
                 "remainingPercentage": 60, "resetDate": "2027-01-01T00:00:00.000Z"},
        "completions": {"hasQuota": true, "isUnlimitedEntitlement": true,
                        "remainingPercentage": 10},
        "premium_interactions": {"hasQuota": false, "isUnlimitedEntitlement": false,
                                 "remainingPercentage": 0},
        "agent": {"hasQuota": true, "isUnlimitedEntitlement": false,
                  "remainingPercentage": 12.5}
    }"#,
    );
    let reading =
        reading_from_reply(&reply, at("2026-12-12T10:00:00Z")).expect("the reply is the read-out");
    // The most used entry comes first: the ring shows it.
    assert_eq!(
        groups(&reading),
        [("agent".to_owned(), 87.5), ("chat".to_owned(), 40.0)]
    );
    assert!(reading
        .limits
        .iter()
        .all(|l| l.window == QuotaWindow::Other));
}

#[test]
fn copilot_with_no_limited_entry_has_no_quota() {
    let reply = reply_with(
        r#"{
        "chat": {"hasQuota": true, "isUnlimitedEntitlement": true, "remainingPercentage": 100},
        "premium_interactions": {"hasQuota": false, "isUnlimitedEntitlement": false,
                                 "remainingPercentage": 0}
    }"#,
    );
    let reading =
        reading_from_reply(&reply, at("2026-12-12T10:00:00Z")).expect("the reply is the read-out");
    assert!(reading.limits.is_empty(), "{:?}", reading.limits);
}

#[test]
fn copilot_reset_at_the_call_time_is_dropped() {
    let reply = reply_with(
        r#"{
        "chat": {"hasQuota": true, "isUnlimitedEntitlement": false,
                 "remainingPercentage": 50, "resetDate": "2026-12-12T10:00:00.000Z"},
        "completions": {"hasQuota": true, "isUnlimitedEntitlement": false,
                        "remainingPercentage": 70, "resetDate": "2027-01-01T00:00:00.000Z"}
    }"#,
    );
    let reading =
        reading_from_reply(&reply, at("2026-12-12T10:00:00Z")).expect("the reply is the read-out");
    let resets: Vec<_> = reading.limits.iter().map(|l| l.resets_at).collect();
    assert_eq!(resets, [None, Some(at("2027-01-01T00:00:00Z"))]);
}

#[test]
fn the_recorded_copilot_reply_parses() {
    let marked = FIXTURE.replacen(
        "\"quotaSnapshots\": {",
        &format!("\"login\": \"{MARKER}\", \"quotaSnapshots\": {{"),
        1,
    );
    assert!(marked.contains(MARKER), "the marker was added to the copy");
    let reading = reading_from_reply(&marked, at("2026-12-12T10:00:00Z"))
        .expect("the recorded reply is the read-out");
    let groups = groups(&reading);
    assert_eq!(groups.len(), 2, "{groups:?}");
    assert_eq!(groups[0].0, "chat");
    assert!((groups[0].1 - 1.4).abs() < 1e-9, "{groups:?}");
    assert_eq!(groups[1], ("completions".to_owned(), 0.0));
    assert_eq!(
        reading.limits[0].resets_at,
        Some(at("2027-01-01T00:00:00Z"))
    );
    let shown = serde_json::to_string(&reading).expect("a reading serializes");
    assert!(!shown.contains(MARKER), "{shown}");
    assert!(!format!("{reading:?}").contains(MARKER));
}

#[test]
fn a_framed_body_reads_by_its_length() {
    let input = "Content-Length: 7\r\n\r\n{\"a\":1}Content-Length: 2\r\n\r\n{}";
    let mut reader = io::Cursor::new(input.as_bytes());
    assert_eq!(
        next_body(&mut reader).ok().flatten().as_deref(),
        Some("{\"a\":1}")
    );
    assert_eq!(next_body(&mut reader).ok().flatten().as_deref(), Some("{}"));
    assert!(matches!(next_body(&mut reader), Ok(None)));
}
