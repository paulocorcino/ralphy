//! The reply of the quota route, from a quota state with a Codex reading and a
//! given clock. No runner: these tests start no read.

use crate::tests::golden;

use std::sync::Arc;

use jiff::Timestamp;

use super::{answer, reply, QuotaQuery, QuotaShared};
use crate::attention::tick::Runs;
use crate::quota::{parse, Line, Outcome, QuotaState};
use crate::session::{Agent, SessionManager};

const THIS_DAEMON: &str = "01JQ0000000000000000000000";
const PEER_DAEMON: &str = "01JQ0000000000000000000001";

fn at(text: &str) -> Timestamp {
    text.parse().expect("a fixed time")
}

/// A state whose Codex reading is the shared reply `quota.read`, the line
/// `ralphy quota read codex --format json` prints, taken at `taken_at`.
fn state_with_codex_reading(taken_at: Timestamp) -> Arc<QuotaState> {
    let text = include_str!("../../../ui-tests/fixtures/quota.read.json");
    let line: serde_json::Value = serde_json::from_str(text).expect("the shared reply is JSON");
    let Some(Line::Ok(limits)) = parse(line.to_string().as_bytes(), "codex") else {
        panic!("the shared reply quota.read is a reading: {line}");
    };
    let state = Arc::new(QuotaState::default());
    state.record(Agent::Codex, Outcome::Reading(limits), taken_at);
    state
}

fn shared(state: Arc<QuotaState>) -> QuotaShared {
    QuotaShared {
        state,
        runner: None,
        sessions: Arc::new(SessionManager::new()),
        daemon_id: Some(THIS_DAEMON.to_owned()),
        runs: Runs::default(),
    }
}

fn agents_for(q: &QuotaShared, repo: &str, now: Timestamp) -> serde_json::Value {
    let query = QuotaQuery {
        repo: Some(repo.to_owned()),
        local: None,
    };
    serde_json::to_value(answer(q, &query, now)).expect("the reply is JSON")["agents"].clone()
}

#[test]
fn a_peer_project_gets_no_local_reading() {
    let now = at("2026-12-11T12:01:00Z");
    let q = shared(state_with_codex_reading(at("2026-12-11T12:00:00Z")));

    let peer = agents_for(&q, &format!("{PEER_DAEMON}/owner/peer-repo"), now);
    assert_eq!(
        peer,
        serde_json::json!([]),
        "a peer's project shows no local value"
    );

    let own = agents_for(&q, &format!("{THIS_DAEMON}/owner/own-repo"), now);
    let codex = own
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["agent"] == "codex"));
    let codex = codex.expect("a row of codex");
    assert_eq!(codex["reading"]["ring"]["percent"], 40, "{own}");
}

#[test]
fn the_quota_reply_is_the_shared_reply() {
    let state = state_with_codex_reading(at("2026-12-11T12:00:00Z"));
    let reply = reply(&state, at("2026-12-11T12:01:00Z"));
    let value = serde_json::to_value(reply).expect("the reply is JSON");
    golden::check("api-quota", value, &[]);
}

#[test]
fn a_run_that_waits_for_a_limit_marks_its_agent() {
    let state = Arc::new(QuotaState::default());
    let text = include_str!("../../../ui-tests/fixtures/quota.read.json");
    let line = text.replace("\"codex\"", "\"grok\"");
    let Some(Line::Ok(limits)) = parse(line.replace('\n', "").as_bytes(), "grok") else {
        panic!("the shared reply is a reading");
    };
    let now = at("2026-12-11T12:00:00Z");
    state.record(Agent::Grok, Outcome::Reading(limits), now);
    let q = shared(state);
    let snapshot = serde_json::json!({
        "v": 1, "plan_agent": "grok", "exec_agent": "grok",
        "phase": { "sleep": { "target_epoch": 1 } },
    });
    let run = crate::attention::RunSource {
        repo: "o/r".to_owned(),
        snapshot: serde_json::from_value(snapshot).expect("a snapshot"),
    };
    q.runs.lock().expect("the runs").live.push(run);

    let rows = agents_for(&q, &format!("{THIS_DAEMON}/o/r"), now);
    let rows = rows.as_array().expect("rows");
    let grok = rows.iter().find(|r| r["agent"] == "grok");
    assert_eq!(grok.expect("a row of grok")["reading"]["refused"], true);
}
