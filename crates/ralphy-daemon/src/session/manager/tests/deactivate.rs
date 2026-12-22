//! Deactivate ends a console and keeps its conversation and its screen.

use std::time::{Duration, Instant};

use super::*;
use crate::session::{Blocked, DeactivateError, Deactivation, LaunchConversation};

/// The one console of the custody record beside `ids`.
fn kept_console(ids: &std::path::Path) -> serde_json::Value {
    let path = ids.with_file_name("consoles").join("custody.json");
    let text = std::fs::read_to_string(path).expect("the custody record exists");
    let record: serde_json::Value = serde_json::from_str(&text).expect("the record parses");
    record["consoles"][0].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn deactivate_ends_the_console_and_keeps_its_conversation_and_screen() {
    let dir = tempfile::tempdir().expect("temp dir");
    let ids = dir.path().join("daemon-session-id");
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.conversation = Some(LaunchConversation {
        id: "c1".to_owned(),
        continued: true,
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
    if !crate::session::Agent::Claude.can_continue() {
        let refused = Err(DeactivateError::Blocked(Blocked::CannotContinue));
        assert_eq!(manager.deactivate(id, |_| false).await, refused);
        manager.close(id);
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(
        manager.get(id).and_then(|i| i.deactivation),
        Some(Deactivation::Ready { .. })
    ) {
        assert!(Instant::now() < deadline, "the console never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let always_on = manager.deactivate(id, |record| record == "rec-1").await;
    assert_eq!(always_on, Err(DeactivateError::AlwaysOn));
    assert!(
        manager.get(id).is_some(),
        "an Always on console keeps running"
    );
    assert_eq!(manager.deactivate(id, |_| false).await, Ok(0));
    assert!(manager.get(id).is_none(), "the session ended");
    let console = kept_console(&ids);
    assert_eq!(
        (&console["ended"], &console["screen"]),
        (&serde_json::json!(true), &serde_json::json!(true)),
        "{console}"
    );
    assert_eq!(
        manager.conversation_to_continue("rec-1", None).as_deref(),
        Some("c1")
    );
    assert!(manager.saved_screen_text("rec-1").is_some());
}
