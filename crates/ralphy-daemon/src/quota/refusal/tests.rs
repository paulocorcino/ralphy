use super::*;
use crate::agent_state::AgentState;
use crate::quota::reading::{Limit, Window};
use crate::quota::Outcome;
use crate::session::SessionId;

fn at(text: &str) -> Timestamp {
    text.parse().expect("a fixed time")
}

fn hour(hour: u8) -> String {
    format!("2027-01-02T{hour:02}:00:00Z")
}

/// A console of `agent` in `done` since `since`, stopped by `stopped`.
fn console(id: SessionId, agent: &str, since: u8, stopped: Option<Stopped>) -> SessionInfo {
    SessionInfo {
        id,
        repo: "o/r".to_owned(),
        agent: agent.to_owned(),
        kind: "agent".to_owned(),
        started_at: 1,
        environment: None,
        name: None,
        checkout: None,
        record: None,
        ephemeral: false,
        agent_state: Some(AgentState {
            state: Some("done".to_owned()),
            since: hour(since),
            detail: None,
            source: None,
            reason: None,
            model: None,
            tool: None,
            background: None,
            background_subagents: None,
            only_background: false,
            stopped,
            resets_at: None,
        }),
        processes: None,
        deactivation: None,
        automatic_sleep: None,
    }
}

fn turn(id: SessionId, since: u8) -> TurnEnd {
    TurnEnd {
        id,
        record: None,
        count: 1,
        since: hour(since),
    }
}

fn half_used(resets_at: &str) -> Outcome {
    Outcome::Reading(vec![Limit {
        group: None,
        window: Window::Other,
        minutes: None,
        used_percent: 51.5,
        resets_at: Some(at(resets_at)),
    }])
}

const RESET: &str = "2027-01-22T06:15:20Z";
const NEXT_RESET: &str = "2027-02-22T06:15:20Z";

/// Whether the ring of Grok shows a refusal at `now`.
fn refused(state: &QuotaState, now: u8) -> bool {
    let shown = state.shown(Agent::Grok, at(&hour(now))).reading;
    shown.expect("a reading").refused
}

#[test]
fn a_refusal_holds_until_a_turn_works() {
    let state = QuotaState::default();
    state.record(Agent::Grok, half_used(RESET), at(&hour(11)));
    let see = |consoles: &[SessionInfo], ends: &[TurnEnd]| {
        state.see_calls(Agent::Grok, Calls::of(Agent::Grok, consoles, ends));
        refused(&state, 11)
    };
    let other = console(1, "claude", 9, Some(Stopped::Limit));
    assert!(!see(&[other], &[]), "the limit of another agent");
    let failed = console(1, "grok", 9, Some(Stopped::Error));
    assert!(!see(&[failed], &[]), "an error is not a limit");
    let stopped = console(2, "grok", 9, Some(Stopped::Limit));
    assert!(see(std::slice::from_ref(&stopped), &[turn(2, 8)]));
    assert!(see(&[], &[]), "the console is closed");
    state.record(Agent::Grok, half_used(RESET), at(&hour(11)));
    assert!(refused(&state, 11), "a new reading of the same window");
    let works = console(3, "grok", 10, None);
    assert!(!see(&[stopped, works], &[turn(3, 10)]));
}

#[test]
fn a_new_window_ends_a_refusal() {
    let state = QuotaState::default();
    state.record(Agent::Grok, half_used(RESET), at(&hour(10)));
    let calls = Calls::of(
        Agent::Grok,
        &[console(1, "grok", 9, Some(Stopped::Limit))],
        &[],
    );
    state.see_calls(Agent::Grok, calls);
    assert!(refused(&state, 10));
    state.record(Agent::Grok, half_used(NEXT_RESET), at(&hour(11)));
    state.see_calls(Agent::Grok, calls);
    assert!(
        !refused(&state, 11),
        "the console still shows the old limit"
    );
}

#[test]
fn a_run_that_waits_for_a_limit_is_a_refusal_of_its_one_agent() {
    let run = |plan: &str, exec: &str, sleeps: bool| {
        let sleep = sleeps.then(|| serde_json::json!({ "target_epoch": 1 }));
        let snapshot = serde_json::json!({
            "v": 1, "plan_agent": plan, "exec_agent": exec, "phase": { "sleep": sleep },
        });
        [RunSource {
            repo: "o/r".to_owned(),
            snapshot: serde_json::from_value(snapshot).expect("a snapshot"),
        }]
    };
    assert!(a_run_waits("grok", &run("grok", "grok", true)));
    assert!(!a_run_waits("grok", &run("grok", "grok", false)));
    assert!(!a_run_waits("grok", &run("claude", "grok", true)));
    assert!(!a_run_waits("claude", &run("claude", "claude", true)));
}
