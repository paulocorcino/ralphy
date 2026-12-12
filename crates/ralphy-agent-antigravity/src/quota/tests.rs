use super::*;

const REPORT: &str = include_str!("../../tests/fixtures/quota_report.json");
const EXHAUSTED: &str = include_str!("../../tests/fixtures/quota_report_exhausted.json");

#[test]
fn the_quota_reset_comes_from_the_exhausted_bucket_of_the_models_group() {
    assert_eq!(
        reset_time(EXHAUSTED, Some("gemini-3.8-flash-low")).as_deref(),
        Some("2026-11-12T16:32:40Z")
    );
    assert_eq!(
        reset_time(EXHAUSTED, Some("claude-sonnet-5-5-low")).as_deref(),
        Some("2026-11-12T17:13:52Z")
    );
    assert_eq!(
        reset_time(EXHAUSTED, Some("gpt-oss-120b-medium")).as_deref(),
        Some("2026-11-12T17:13:52Z")
    );
}

#[test]
fn no_exhausted_bucket_gives_no_reset() {
    assert_eq!(reset_time(REPORT, Some("gemini-3.8-flash-low")), None);
    assert_eq!(reset_time(REPORT, Some("claude-opus-5-5-low")), None);
}

#[test]
fn a_spent_bucket_of_another_group_gives_no_reset() {
    assert_eq!(reset_time(EXHAUSTED, Some("gemini-4-argon-medium")), None);
}

#[test]
fn the_latest_of_several_spent_buckets_is_the_reset() {
    let both = EXHAUSTED.replace(
        r#""remaining_fraction":0.9955034852027893"#,
        r#""remaining_fraction":0"#,
    );
    assert_eq!(
        reset_time(&both, Some("gemini-3.8-flash-low")).as_deref(),
        Some("2026-11-19T11:32:40Z")
    );
}

#[test]
fn no_model_or_an_unreadable_answer_gives_no_reset() {
    assert_eq!(reset_time(EXHAUSTED, None), None);
    assert_eq!(reset_time(EXHAUSTED, Some("other-model")), None);
    assert_eq!(reset_time("not json", Some("gemini-3.8-flash-low")), None);
    assert_eq!(reset_time("{}", Some("gemini-3.8-flash-low")), None);
}

#[test]
fn the_quota_argv_reads_the_owned_root_with_no_model() {
    let args = quota_args(Path::new("/r"));
    assert_eq!(
        args,
        ["--gemini_dir=/r", "-p", "/quota", "--output-format", "json"]
    );
}

const UNUSED: &str = include_str!("../../tests/fixtures/quota_report_unused.json");

#[test]
fn the_antigravity_reading_keeps_every_group() {
    let reading = reading_from_stdout(REPORT).expect("the fixture is a read-out");
    let rows: Vec<(Option<&str>, QuotaWindow)> = reading
        .limits
        .iter()
        .map(|l| (l.group.as_deref(), l.window))
        .collect();
    assert_eq!(
        rows,
        [
            (Some("Gemini Models"), QuotaWindow::Weekly),
            (Some("Gemini Models"), QuotaWindow::FiveHour),
            (Some("Claude and GPT models"), QuotaWindow::Weekly),
            (Some("Claude and GPT models"), QuotaWindow::FiveHour),
            (Some("Gemini 4 Argon"), QuotaWindow::Weekly),
        ]
    );
    let used: Vec<String> = reading
        .limits
        .iter()
        .map(|l| format!("{:.2}", l.used_percent))
        .collect();
    assert_eq!(used, ["0.45", "1.10", "0.00", "0.00", "2.38"]);
}

#[test]
fn an_unused_antigravity_limit_has_no_reset_time() {
    let reading = reading_from_stdout(UNUSED).expect("the fixture is a read-out");
    let limit = &reading.limits[0];
    let (called_at, _) = ralphy_time::parse_rfc3339("2026-11-12T12:00:00Z").expect("a time");
    assert!(limit.used_percent <= 0.0);
    assert_eq!(limit.shown_reset(called_at), None);
}

#[test]
fn a_reply_that_is_not_the_read_out_is_unreadable() {
    assert_eq!(
        reading_from_stdout("not json").unwrap_err(),
        QuotaFailure::Unreadable
    );
    assert_eq!(
        reading_from_stdout("{}").unwrap_err(),
        QuotaFailure::Unreadable
    );
}
