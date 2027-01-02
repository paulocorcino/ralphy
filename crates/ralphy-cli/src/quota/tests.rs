use super::*;
use ralphy_core::quota::{LockReason, QuotaWindow};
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

fn no_version() -> Option<String> {
    panic!("only a Claude read looks for the version")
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
            limit(QuotaWindow::FiveHour, 300, 12.0, "2026-12-11T14:00:00Z"),
        ],
    };
    let line = quota_line(
        CliAgent::Codex,
        at("2026-12-11T10:00:00Z"),
        no_version,
        |_| Some(Ok(reading)),
    );
    crate::golden::check("quota.read", parsed(&line), &[]);
}

#[test]
fn a_used_limit_whose_reset_is_not_later_than_the_call_is_dropped() {
    let now = at("2026-12-11T10:00:00Z");
    let reading = QuotaReading {
        limits: vec![
            limit(QuotaWindow::Weekly, 10_080, 40.0, "2026-12-17T10:00:00Z"),
            limit(QuotaWindow::FiveHour, 300, 12.0, "2026-12-11T10:00:00Z"),
            limit(QuotaWindow::Other, 60, 90.0, "2026-12-11T09:00:00Z"),
            limit(QuotaWindow::Other, 30, 0.0, "2026-12-11T09:00:00Z"),
        ],
    };
    let line = parsed(&quota_line(CliAgent::Codex, now, no_version, |_| {
        Some(Ok(reading))
    }));
    let minutes: Vec<_> = line["limits"]
        .as_array()
        .expect("the limits are a list")
        .iter()
        .map(|l| l["minutes"].clone())
        .collect();
    // The ended windows are gone; the unused one stays, with no reset time.
    assert_eq!(minutes, [json!(10_080), json!(30)]);
    assert_eq!(line["limits"][1]["resets_at"], Value::Null);
}

#[test]
fn an_agent_without_a_read_out_prints_none() {
    let now = at("2026-12-11T10:00:00Z");
    let with_read_out = [
        CliAgent::Codex,
        CliAgent::Claude,
        CliAgent::Antigravity,
        CliAgent::Copilot,
        CliAgent::Grok,
    ];
    for agent in CliAgent::ALL
        .into_iter()
        .filter(|a| !with_read_out.contains(a))
    {
        let line = quota_line(agent, now, no_version, |_| None);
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
    let line = quota_line(
        CliAgent::Codex,
        at("2026-12-11T10:00:00Z"),
        no_version,
        |_| Some(Err(QuotaFailure::TimedOut)),
    );
    assert_eq!(
        parsed(&line),
        json!({"status": "failed", "agent": "codex", "reason": "timed_out"})
    );
}

#[test]
fn quota_read_covers_antigravity_and_copilot() {
    let now = at("2026-12-11T10:00:00Z");
    let reading = |group: &str, used: f64| QuotaReading {
        limits: vec![QuotaLimit {
            group: Some(group.to_owned()),
            window: QuotaWindow::Other,
            minutes: None,
            used_percent: used,
            resets_at: None,
        }],
    };
    let agy = parsed(&quota_line(
        CliAgent::Antigravity,
        now,
        no_version,
        |agent| {
            assert_eq!(agent, CliAgent::Antigravity);
            Some(Ok(reading("Gemini Models", 20.0)))
        },
    ));
    assert_eq!(agy["status"], "ok");
    assert_eq!(agy["agent"], "antigravity");
    assert_eq!(agy["limits"][0]["group"], "Gemini Models");

    let copilot = parsed(&quota_line(CliAgent::Copilot, now, no_version, |_| {
        Some(Ok(reading("chat", 1.4)))
    }));
    assert_eq!(copilot["status"], "ok");
    assert_eq!(copilot["limits"][0]["group"], "chat");

    let unlimited = parsed(&quota_line(CliAgent::Copilot, now, no_version, |_| {
        Some(Ok(QuotaReading { limits: vec![] }))
    }));
    assert_eq!(unlimited["status"], "none");
    assert_eq!(unlimited["limits"], Value::Null);
}

#[test]
fn a_locked_claude_read_prints_locked() {
    let calls = std::cell::RefCell::new(Vec::new());
    let line = quota_line(
        CliAgent::Claude,
        at("2026-12-11T10:00:00Z"),
        || {
            calls.borrow_mut().push("version");
            Some("2.1.332 (Claude Code)".to_owned())
        },
        |_| {
            calls.borrow_mut().push("read");
            Some(Err(QuotaFailure::Locked(LockReason::Spent)))
        },
    );
    assert_eq!(
        *calls.borrow(),
        ["version", "read"],
        "the version comes first"
    );
    crate::golden::check("quota.read--locked", parsed(&line), &[]);
}
