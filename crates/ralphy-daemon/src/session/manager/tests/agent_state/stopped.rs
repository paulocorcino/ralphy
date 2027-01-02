//! A turn that a usage limit or another error ended: what the agent block
//! says, and the turn end it does not count.

use super::*;
use crate::agent_state::Stopped;
use crate::routes::{answer, QuotaQuery, QuotaShared};

const PROMPT: &str = "{\"event\":\"UserPromptSubmit\",\"session_id\":\"s1\",\"ts\":\"t0\"}\n";

/// A Claude turn that failed for `failure`.
fn failed(failure: &str) -> String {
    format!(
        "{{\"event\":\"StopFailure\",\"session_id\":\"s1\",\"failure\":\"{failure}\",\
         \"resets_at\":\"2026-12-20T20:07:00Z\",\"ts\":\"t1\"}}\n"
    )
}

#[test]
fn a_turn_the_usage_limit_ended_says_so_until_the_next_prompt() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (path, mut tail, mut status) = claude_tail(dir.path());
    let mut blocks = Vec::new();
    for (i, line) in (0u64..).zip([PROMPT, &failed("limit"), PROMPT, &failed("error")]) {
        append(&path, line);
        status.on_tick(&tail.read_lines(), at(i), None);
        let block = status.shown_at(at(i)).expect("a state");
        blocks.push((block.state, block.stopped, block.resets_at));
    }
    let word = |w: &str| Some(w.to_owned());
    assert_eq!(
        blocks,
        [
            (word("working"), None, None),
            (
                word("done"),
                Some(Stopped::Limit),
                word("2026-12-20T20:07:00Z")
            ),
            (word("working"), None, None),
            (word("done"), Some(Stopped::Error), None),
        ]
    );
    assert_eq!(status.turn_ends(), None, "a failed turn is not a turn end");
}

#[tokio::test]
async fn a_grok_console_stopped_by_a_limit_marks_its_quota() {
    let dir = tempfile::tempdir().expect("temp dir");
    let manager = Arc::new(SessionManager::new());
    let (id, _att, sess, status) = hooked_command(&manager, dir.path(), ("grok", None));
    let at = |text: &str| text.parse::<jiff::Timestamp>().expect("a fixed time");
    let now = at("2027-01-02T12:00:00Z");
    let quota = Arc::new(crate::quota::QuotaState::default());
    let line = concat!(
        r#"{"status":"ok","agent":"grok","limits":[{"group":"Plan","window":"other","#,
        r#""minutes":null,"used_percent":51.5,"resets_at":"2027-01-22T06:15:20Z"}]}"#
    );
    let Some(crate::quota::Line::Ok(limits)) = crate::quota::parse(line.as_bytes(), "grok") else {
        panic!("the line is a reading");
    };
    quota.record(
        crate::session::Agent::Grok,
        crate::quota::Outcome::Reading(limits),
        now,
    );
    let shared = QuotaShared {
        state: quota,
        runner: None,
        sessions: Arc::clone(&manager),
        daemon_id: None,
        runs: crate::attention::tick::Runs::default(),
    };
    let refused = || {
        let reply = answer(&shared, &QuotaQuery::default(), now);
        let reply = serde_json::to_value(reply).expect("the reply is JSON");
        let rows = reply["agents"].as_array().expect("rows").clone();
        let row = rows.iter().find(|r| r["agent"] == "grok");
        row.expect("a row of grok")["reading"]["refused"].clone()
    };
    assert_eq!(refused(), false);
    append(&status, PROMPT);
    append(
        &status,
        &failed("limit").replace("t1", "2027-01-02T11:00:00Z"),
    );
    sess.poll_status(SystemTime::now(), None);
    assert_eq!(refused(), true);
    manager.close(id);
}
