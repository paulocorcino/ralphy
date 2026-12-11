use super::*;
use ralphy_core::quota::QuotaWindow;
use serde_json::Value;

fn at(text: &str) -> Timestamp {
    ralphy_time::parse_rfc3339(text)
        .map(|(t, _)| t)
        .expect("the test time is RFC 3339")
}

fn parsed(line: &str) -> Value {
    assert!(!line.contains('\n'), "the reading is one line: {line}");
    serde_json::from_str(line).expect("the line is JSON")
}

fn limit(window: QuotaWindow, minutes: u32, used: f64, resets_at: &str) -> QuotaLimit {
    QuotaLimit {
        group: None,
        window,
        minutes: Some(minutes),
        used_percent: used,
        resets_at: Some(at(resets_at)),
    }
}

#[test]
fn quota_read_prints_the_shared_reply() {
    let reading = QuotaReading {
        limits: vec![
            limit(QuotaWindow::Weekly, 10_080, 40.0, "2026-12-17T10:00:00Z"),
            // A reset that is not later than the call shows no reset time.
            limit(QuotaWindow::FiveHour, 300, 12.0, "2026-12-11T09:00:00Z"),
        ],
    };
    let line = quota_line(CliAgent::Codex, at("2026-12-11T10:00:00Z"), || Ok(reading));
    crate::golden::check("quota.read", parsed(&line), &[]);
}

#[test]
fn an_agent_without_a_read_out_prints_none() {
    let now = at("2026-12-11T10:00:00Z");
    for agent in CliAgent::ALL.into_iter().filter(|a| *a != CliAgent::Codex) {
        let line = quota_line(agent, now, || panic!("{agent:?} has no read-out"));
        assert_eq!(
            parsed(&line),
            json!({"status": "none", "agent": agent.cli_name()})
        );
    }
    let kimi = QuotaCommand::Read {
        agent: CliAgent::Kimi,
        format: QuotaFormat::Json,
    };
    quota(&kimi).expect("a quota read of kimi exits 0");
}

#[test]
fn a_failed_quota_read_prints_its_reason_only() {
    let line = quota_line(CliAgent::Codex, at("2026-12-11T10:00:00Z"), || {
        Err(QuotaFailure::TimedOut)
    });
    assert_eq!(
        parsed(&line),
        json!({"status": "failed", "agent": "codex", "reason": "timed_out"})
    );
}
