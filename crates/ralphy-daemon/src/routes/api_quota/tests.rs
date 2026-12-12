//! The reply of the quota route, from a quota state with a Codex reading and a
//! given clock. No runner: these tests start no read.

use crate::tests::golden;

use std::sync::Arc;

use jiff::Timestamp;

use super::{answer, reply, QuotaQuery, QuotaShared};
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
        .and_then(|rows| rows.iter().find(|row| row["agent"] == "codex"))
        .unwrap_or(&serde_json::Value::Null);
    assert_eq!(codex["reading"]["ring"]["percent"], 40, "{own}");
}

#[test]
fn the_quota_reply_is_the_shared_reply() {
    let state = state_with_codex_reading(at("2026-12-11T12:00:00Z"));
    let reply = reply(&state, at("2026-12-11T12:01:00Z"));
    let value = serde_json::to_value(reply).expect("the reply is JSON");
    golden::check("api-quota", value, &[]);
}
