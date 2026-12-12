use super::*;

fn at(text: &str) -> Timestamp {
    ralphy_time::parse_rfc3339(text)
        .expect("the test writes a valid time")
        .0
}

fn limit(used_percent: f64, resets_at: Option<Timestamp>) -> QuotaLimit {
    QuotaLimit {
        group: None,
        window: QuotaWindow::Weekly,
        minutes: Some(10080),
        used_percent,
        resets_at,
    }
}

#[test]
fn no_reset_time_for_an_unused_limit_or_a_past_one() {
    let called_at = at("2026-12-11T12:00:00Z");
    let later = at("2026-12-17T10:00:00Z");
    // (case, used percent, reset in the reply, reset shown)
    let rows = [
        ("unused limit", 0.0, Some(later), None),
        ("reset not later than the call", 40.0, Some(called_at), None),
        ("later reset", 40.0, Some(later), Some(later)),
    ];
    for (case, used, reset, shown) in rows {
        assert_eq!(limit(used, reset).shown_reset(called_at), shown, "{case}");
    }
}

#[test]
fn a_quota_reading_serializes_to_the_cli_shape() {
    let reading = QuotaReading {
        limits: vec![
            limit(40.0, Some(at("2026-12-17T10:00:00Z"))),
            QuotaLimit {
                group: Some("Gemini Models".to_owned()),
                window: QuotaWindow::Other,
                minutes: None,
                used_percent: 12.5,
                resets_at: None,
            },
            QuotaLimit {
                window: QuotaWindow::FiveHour,
                minutes: Some(300),
                ..limit(0.0, None)
            },
        ],
    };
    let json = serde_json::to_value(&reading).expect("a reading serializes");
    let expected = serde_json::json!({"limits": [
        {"group": null, "window": "weekly", "minutes": 10080, "used_percent": 40.0,
         "resets_at": "2026-12-17T10:00:00Z"},
        {"group": "Gemini Models", "window": "other", "minutes": null, "used_percent": 12.5,
         "resets_at": null},
        {"group": null, "window": "five_hour", "minutes": 300, "used_percent": 0.0,
         "resets_at": null},
    ]});
    assert_eq!(json, expected);
    let back: QuotaReading = serde_json::from_value(json).expect("the shape reads back");
    assert_eq!(back, reading);
}
