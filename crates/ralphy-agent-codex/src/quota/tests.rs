use super::*;

/// A real-shaped reply: weekly window as `primary`, the account id is the marker.
const FIXTURE: &str = include_str!("../../tests/fixtures/rate_limits_read.json");

/// The text every fixture puts in its account id and its other text.
const MARKER: &str = "quota-secret-marker";

fn reply_with(primary: &str, secondary: &str) -> String {
    format!(
        r#"{{"id":2,"result":{{"rateLimits":{{"primary":{primary},"secondary":{secondary}}},
        "accountId":"{MARKER}"}}}}"#
    )
}

fn window_minutes(reading: &QuotaReading) -> Vec<(QuotaWindow, Option<u32>, f64)> {
    reading
        .limits
        .iter()
        .map(|l| (l.window, l.minutes, l.used_percent))
        .collect()
}

#[test]
fn codex_windows_are_known_by_their_length() {
    let reading = reading_from_reply(FIXTURE).expect("the fixture is the read-out");
    assert_eq!(
        window_minutes(&reading),
        [
            (QuotaWindow::Weekly, Some(10080), 40.0),
            (QuotaWindow::FiveHour, Some(300), 12.0),
        ]
    );
    let swapped = reply_with(
        r#"{"usedPercent":5,"windowDurationMins":300,"resetsAt":"2026-12-11T15:00:00Z"}"#,
        r#"{"usedPercent":7.5,"windowDurationMins":1440,"resetsAt":null}"#,
    );
    let reading = reading_from_reply(&swapped).expect("the variant is the read-out");
    assert_eq!(
        window_minutes(&reading),
        [
            (QuotaWindow::FiveHour, Some(300), 5.0),
            (QuotaWindow::Other, Some(1440), 7.5),
        ]
    );
}

#[test]
fn codex_reset_times_read_as_seconds_or_rfc3339() {
    let resets = |reply: &str| -> Vec<Option<String>> {
        let reading = reading_from_reply(reply).expect("the reply is the read-out");
        let resets = reading
            .limits
            .iter()
            .map(|l| l.resets_at.map(ralphy_time::secs_z));
        resets.collect()
    };
    let week = Some("2026-12-17T10:00:00Z".to_owned());
    let hours = Some("2026-12-11T15:00:00Z".to_owned());
    assert_eq!(resets(FIXTURE), [week.clone(), hours.clone()]);
    let text = reply_with(
        r#"{"usedPercent":1,"windowDurationMins":10080,"resetsAt":"2026-12-17T10:00:00Z"}"#,
        r#"{"usedPercent":1,"windowDurationMins":300,"resetsAt":"2026-12-11T12:00:00-03:00"}"#,
    );
    assert_eq!(resets(&text), [week, hours]);
}

#[test]
fn the_codex_reading_keeps_no_account_id() {
    assert!(FIXTURE.contains(MARKER), "the fixture carries the marker");
    let reading = reading_from_reply(FIXTURE).expect("the fixture is the read-out");
    let json = serde_json::to_string(&reading).expect("a reading serializes");
    assert!(!json.contains(MARKER), "{json}");
    assert!(!format!("{reading:?}").contains(MARKER));
}

#[test]
fn an_unreadable_codex_reply_fails_without_its_text() {
    let replies = [
        format!(r#"{{"id":2,"result":{{"accountId":"{MARKER}"}}}}"#),
        format!(r#"{{"id":2,"error":{{"code":-32600,"message":"{MARKER}"}}}}"#),
        reply_with(&format!(r#"{{"usedPercent":"{MARKER}"}}"#), "null"),
        reply_with(
            &format!(r#"{{"usedPercent":1,"resetsAt":"{MARKER}"}}"#),
            "null",
        ),
        format!("{MARKER} is not JSON"),
    ];
    for reply in replies {
        let err = reading_from_reply(&reply).expect_err("the reply is not the read-out");
        assert_eq!(err, QuotaFailure::Unreadable, "{reply}");
        for text in [err.to_string(), format!("{err:?}")] {
            assert!(!text.contains(MARKER), "{text}");
        }
    }
}

#[test]
fn a_line_longer_than_the_limit_is_a_read_failure() {
    let mut input = std::io::Cursor::new(b"ok\r\n12345\nexact\n".to_vec());
    assert_eq!(
        next_line(&mut input, 5).expect("a line").as_deref(),
        Some("ok")
    );
    assert_eq!(
        next_line(&mut input, 5).expect("a line").as_deref(),
        Some("12345")
    );
    let err = next_line(&mut input, 4).expect_err("a line of 5 bytes is over 4");
    assert_eq!(err.kind(), std::io::ErrorKind::Other);
}

#[test]
fn the_reader_stops_at_a_line_over_the_limit_and_keeps_the_lines_before() {
    let mut text = b"first\n".to_vec();
    text.extend(std::iter::repeat_n(
        b'x',
        usize::try_from(MAX_LINE_BYTES).expect("fits") + 10,
    ));
    text.extend(b"\nafter\n");
    let lines = read_lines(std::io::Cursor::new(text));
    assert_eq!(lines.recv().as_deref(), Ok("first"));
    assert!(lines.recv().is_err(), "the long line ends the lines");
}
