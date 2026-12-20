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
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while kept_conversation(&ids) != continues {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            kept_conversation(&ids)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    manager.close(id);
}
