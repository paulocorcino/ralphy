//! The stored quota readings: the pinned fields, a restart, a file that cannot
//! be read, and the owner-only mode.

use jiff::Timestamp;

use super::FILE;
use crate::quota::{parse, Line, Outcome, QuotaState};
use crate::session::Agent;

const MARKER: &str = "quota-secret-marker";
const TAKEN: &str = "2026-12-11T12:00:00Z";

/// A line of `ralphy quota read` with vendor text the daemon must not keep.
fn vendor_line() -> String {
    format!(
        concat!(
            r#"{{"status":"ok","agent":"codex","account_id":"{m}","email":"{m}@x.test","#,
            r#""limits":[{{"group":null,"window":"weekly","minutes":10080,"#,
            r#""used_percent":40.0,"resets_at":"2026-12-17T10:00:00Z","note":"{m}"}}]}}"#
        ),
        m = MARKER
    )
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a fixed time")
}

fn a_codex_reading(state: &QuotaState, taken_at: Timestamp) {
    let Some(Line::Ok(limits)) = parse(vendor_line().as_bytes(), "codex") else {
        panic!("the vendor line is a reading");
    };
    state.record(Agent::Codex, Outcome::Reading(limits), taken_at);
}

fn stored_text(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join(FILE)).expect("the file of readings")
}

#[test]
fn the_stored_quota_file_holds_only_the_pinned_fields() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let state = QuotaState::default();
    state.attach(dir.path());
    a_codex_reading(&state, at(TAKEN));

    let text = stored_text(dir.path());
    assert!(!text.contains(MARKER), "no vendor text is stored: {text}");
    let want = serde_json::json!({
        "version": 1,
        "agents": {"codex": {
            "taken_at": TAKEN,
            "limits": [{
                "group": null,
                "window": "weekly",
                "minutes": 10080,
                "used_percent": 40.0,
                "resets_at": "2026-12-17T10:00:00Z"
            }]
        }}
    });
    let got: serde_json::Value = serde_json::from_str(&text).expect("the file is JSON");
    assert_eq!(got, want);
}

#[test]
fn a_stored_reading_survives_a_restart_with_its_time() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let first = QuotaState::default();
    first.attach(dir.path());
    a_codex_reading(&first, at(TAKEN));

    let restarted = QuotaState::default();
    restarted.attach(dir.path());
    let shown = restarted
        .shown(Agent::Codex, at("2026-12-11T12:10:00Z"))
        .reading
        .expect("the reading came back");
    assert_eq!(shown.taken_at, TAKEN);
    assert_eq!(shown.ring.percent, 40);
}

#[test]
fn an_unreadable_quota_file_is_ignored() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let now = at("2026-12-11T12:10:00Z");
    let files: [&[u8]; 2] = [
        &[0x00, 0xff, 0x13, 0x7f, 0xc3, 0x28, 0x9a],
        br#"{"version":2,"agents":{"codex":{"taken_at":"2026-12-11T12:00:00Z","limits":[
            {"group":null,"window":"weekly","minutes":10080,"used_percent":40.0,
             "resets_at":null}]}}}"#,
    ];
    for bytes in files {
        std::fs::write(dir.path().join(FILE), bytes).expect("a bad file");
        let state = QuotaState::default();
        state.attach(dir.path());
        assert_eq!(state.shown(Agent::Codex, now).reading, None);
    }
}

#[test]
fn the_quota_file_is_owner_only() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let state = QuotaState::default();
    state.attach(dir.path());
    a_codex_reading(&state, at(TAKEN));
    let owner_only = crate::owner_only::is_owner_only(&dir.path().join(FILE));
    assert!(owner_only.expect("the mode is readable"));
}

#[test]
fn a_refusal_survives_a_restart() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let state = QuotaState::default();
    state.attach(dir.path());
    let Some(Line::Ok(limits)) = parse(vendor_line().as_bytes(), "codex") else {
        panic!("the vendor line is a reading");
    };
    state.record(Agent::Grok, Outcome::Reading(limits), at(TAKEN));
    let calls = crate::quota::refusal::Calls {
        refused_at: Some(at(TAKEN)),
        worked_at: None,
    };
    state.see_calls(Agent::Grok, calls);

    let again = QuotaState::default();
    again.attach(dir.path());
    let shown = again.shown(Agent::Grok, at(TAKEN)).reading;
    assert!(shown.expect("the stored reading").refused);
}
