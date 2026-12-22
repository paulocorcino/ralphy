//! The conversation of a console, from its hook lines to the custody record.

use super::*;

/// The conversation of the one console in the custody record beside `ids`.
fn kept_conversation(ids: &std::path::Path) -> serde_json::Value {
    let path = ids.with_file_name("consoles").join("custody.json");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let record: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    record["consoles"][0]["conversation"].clone()
}

/// A launch id counts once the operator sends a prompt in it: Claude Code has
/// no conversation to resume before then (ADR-0083 D22).
#[tokio::test(flavor = "multi_thread")]
async fn a_first_prompt_makes_the_launch_conversation_one_to_continue() {
    let dir = tempfile::tempdir().expect("temp dir");
    let ids = dir.path().join("daemon-session-id");
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    let files = crate::agent_state::StatusFiles::for_session(dir.path(), 1);
    let status = files.status.clone();
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.status = Some(files);
    spec.conversation = Some(crate::session::LaunchConversation {
        id: "c1".to_owned(),
        continued: false,
    });
    let (id, _att) = manager
        .spawn_attached(
            "owner/r".to_owned(),
            "claude".to_owned(),
            "agent".to_owned(),
            None,
            None,
            Some("rec-1".to_owned()),
            spec,
        )
        .expect("the platform shell must spawn");
    let launched = serde_json::json!({ "id": "c1", "can_continue": false });
    assert_eq!(kept_conversation(&ids), launched);

    let prompt = "{\"event\":\"UserPromptSubmit\",\"session_id\":\"c1\",\"ts\":\"t\"}\n";
    append(&status, prompt);
    let continues = serde_json::json!({ "id": "c1", "can_continue": true });
    wait_for_kept(&ids, &continues).await;
    manager.close(id);
}

/// Wait until the custody record beside `ids` keeps `want`.
async fn wait_for_kept(ids: &std::path::Path, want: &serde_json::Value) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while kept_conversation(ids) != *want {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            kept_conversation(ids)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// An `OpenCode` launch gives no id: the record learns the conversation from
/// the turn source, and it counts once a prompt runs in it (ADR-0083 D22).
#[tokio::test(flavor = "multi_thread")]
async fn the_turn_source_gives_the_record_a_conversation_the_launch_did_not_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let ids = dir.path().join("daemon-session-id");
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    let agent = crate::session::Agent::OpenCode;
    let files = crate::agent_state::StatusFiles::for_agent(agent, dir.path(), 1)
        .expect("OpenCode has a turn source");
    let status = files.status.clone();
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.status = Some(files);
    let (id, _att) = manager
        .spawn_attached(
            "owner/r".to_owned(),
            "opencode".to_owned(),
            "agent".to_owned(),
            None,
            None,
            Some("rec-1".to_owned()),
            spec,
        )
        .expect("the platform shell must spawn");
    assert_eq!(kept_conversation(&ids), serde_json::Value::Null);

    append(
        &status,
        "{\"event\":\"session.created\",\"session_id\":\"ses_a\",\"ts\":\"t\"}\n",
    );
    let opened = serde_json::json!({ "id": "ses_a", "can_continue": false });
    wait_for_kept(&ids, &opened).await;
    append(
        &status,
        "{\"event\":\"session.status\",\"session_id\":\"ses_a\",\"ts\":\"t\"}\n",
    );
    let continues = serde_json::json!({ "id": "ses_a", "can_continue": true });
    wait_for_kept(&ids, &continues).await;
    manager.close(id);
}
