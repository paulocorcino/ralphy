//! A launch for a desk record continues the conversation that the record
//! keeps, unless it asks for a new one (ADR-0083 D1, D21).

use super::*;

/// A desk with the window `rec-1`, and an inactive console of it whose
/// conversation `c1` can continue.
fn inactive_console(dir: &std::path::Path) {
    let window = serde_json::json!({
        "id": "rec-1", "kind": "agent", "repo": "owner/statelab", "agent": "claude",
        "rect": { "left": 0, "top": 0, "width": 100, "height": 100 },
    });
    let desk = serde_json::json!({ "windows": [window], "fences": [] });
    let desk = serde_json::from_value(desk).expect("a desk");
    ralphy_daemon::desk::save_to(&desk, &dir.join("desk.toml")).expect("write the desk");
    let record = serde_json::json!({ "version": 1, "consoles": [{
        "record": "rec-1", "session": 1, "repo": "owner/statelab", "agent": "claude",
        "kind": "agent", "checkout": null, "environment": null, "root": null,
        "screen": false, "ended": true,
        "conversation": { "id": "c1", "can_continue": true },
    }]});
    std::fs::create_dir_all(dir.join("consoles")).expect("create the consoles folder");
    let custody = dir.join("consoles").join("custody.json");
    std::fs::write(custody, record.to_string()).expect("write the custody record");
}

/// The arguments of the console opened with `fields`, without spaces, then its
/// end.
async fn argv_of(port: u16, fields: serde_json::Value) -> String {
    let mut ws = page::console(port, fields).await;
    ws.send(terminal(b"argv\r"))
        .await
        .expect("send the argv request");
    let got = read_echo(&mut ws, |flat| flat.contains("ARGV:--")).await;
    ws.send(terminal(b"quit\r")).await.expect("send quit");
    wait_for_no_session(port).await;
    flatten(&got)
}

#[cfg(windows)]
#[tokio::test]
async fn a_launch_for_a_record_continues_its_conversation_unless_it_asks_for_a_new_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    inactive_console(dir.path());
    let (port, _store) = start_daemon(dir.path()).await;
    let launch =
        serde_json::json!({ "repo": "owner/statelab", "agent": "claude", "record": "rec-1" });

    let continued = argv_of(port, launch.clone()).await;
    assert!(continued.contains("ARGV:--resumec1--"), "{continued}");

    let mut new = launch;
    new["new"] = serde_json::json!(1);
    let started = argv_of(port, new).await;
    assert!(started.contains("ARGV:--session-id"), "{started}");
    assert!(!started.contains("--resume"), "{started}");
}
