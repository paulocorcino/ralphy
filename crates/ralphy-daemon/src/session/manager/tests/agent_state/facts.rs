//! What the agent state shows besides the state: the model and the current
//! tool, and the vendor session id that stays inside the daemon.

use super::*;

/// A Claude status line of `event`, from the session `s1`, with `extra`
/// fields after the event.
fn line(event: &str, extra: &str) -> String {
    format!("{{\"event\":\"{event}\",\"session_id\":\"s1\"{extra},\"ts\":\"{event}\"}}\n")
}

/// The model and the current tool an [`AgentStatus`] shows at `now`.
fn facts(status: &AgentStatus, now: SystemTime) -> (Option<String>, Option<String>) {
    let block = status.shown_at(now).expect("a state");
    (block.model, block.tool)
}

#[test]
fn the_agent_state_shows_the_model_and_the_current_tool() {
    let mut status = AgentStatus::new(1, Some(HookVendor::Claude), None);
    let lines = [
        line("SessionStart", ",\"model\":\"claude-opus-4\""),
        line("UserPromptSubmit", ""),
        line("PreToolUse", ",\"tool_name\":\"Bash\""),
    ];
    status.on_tick(&lines, at(0), None);
    assert_eq!(
        facts(&status, at(0)),
        (Some("claude-opus-4".into()), Some("Bash".into()))
    );
}

#[test]
fn the_current_tool_clears_when_the_tool_ends() {
    let mut status = AgentStatus::new(1, Some(HookVendor::Claude), None);
    let start = [
        line("UserPromptSubmit", ""),
        line("PreToolUse", ",\"tool_name\":\"Bash\""),
    ];
    status.on_tick(&start, at(0), None);
    assert_eq!(facts(&status, at(0)).1.as_deref(), Some("Bash"));
    status.on_tick(
        &[line("PostToolUse", ",\"tool_name\":\"Bash\"")],
        at(1),
        None,
    );
    assert_eq!(facts(&status, at(1)).1, None, "the tool ended");
    status.on_tick(
        &[line("PreToolUse", ",\"tool_name\":\"Read\"")],
        at(2),
        None,
    );
    assert_eq!(facts(&status, at(2)).1.as_deref(), Some("Read"));
    status.on_tick(&[line("Stop", "")], at(3), None);
    assert_eq!(facts(&status, at(3)).1, None, "the turn ended");
}

/// The vendor session id can resume the vendor's session, so the daemon
/// keeps it and no reply carries it.
#[tokio::test]
async fn no_sessions_reply_carries_the_vendor_session_id() {
    const VENDOR: &str = "vendor-sess-r8-unique";
    let manager = Arc::new(SessionManager::new());
    let dir = tempfile::tempdir().expect("temp dir");
    let (id, _att, sess, status) = hooked_console(&manager, dir.path());
    let start = format!(
        "{{\"event\":\"SessionStart\",\"session_id\":\"{VENDOR}\",\
         \"model\":\"claude-opus-4\",\"ts\":\"t0\"}}\n"
    );
    append(&status, &start);
    let asks = format!(
        "{{\"event\":\"PermissionRequest\",\"session_id\":\"{VENDOR}\",\
         \"tool_name\":\"Bash\",\"ts\":\"t1\"}}\n"
    );
    append(&status, &asks);
    sess.poll_status(SystemTime::now(), None);
    assert_eq!(manager.vendor_session(id).as_deref(), Some(VENDOR));

    let infos = manager.list_at(SystemTime::now());
    let hosted: Vec<_> = infos
        .iter()
        .cloned()
        .map(|info| crate::routes::hosted_session(info, "daemon", "windows"))
        .collect();
    let sessions_body = serde_json::to_string(&hosted).expect("the sessions body");
    assert!(
        sessions_body.contains("permission: Bash"),
        "{sessions_body}"
    );
    assert!(!sessions_body.contains(VENDOR), "{sessions_body}");

    let runs = crate::attention::RunsRead::default();
    let requests = crate::attention::list(&infos, &runs, &|_| false);
    assert_eq!(requests.len(), 1, "the console waits");
    let attention_body = serde_json::to_string(&requests).expect("the attention body");
    assert!(!attention_body.contains(VENDOR), "{attention_body}");
    manager.close(id);
}

/// The `done` of the conversation before is not the state of the one the
/// window shows now.
#[test]
fn a_conversation_that_sends_no_line_hides_the_state_until_it_is_left() {
    let mut status = AgentStatus::new(1, Some(HookVendor::Grok), None);
    let start = vec![r#"{"event":"SessionStart","session_id":"s","ts":"t"}"#.to_owned()];
    assert!(status.on_tick(&start, SystemTime::UNIX_EPOCH, None));
    let shown = |status: &AgentStatus| status.shown_at(SystemTime::UNIX_EPOCH).expect("a block");
    assert_eq!(shown(&status).state.as_deref(), Some("done"));

    status.set_outside(true);
    assert!(status.on_tick(&[], SystemTime::UNIX_EPOCH, None));
    assert_eq!(shown(&status).state, None);

    status.set_outside(false);
    assert!(status.on_tick(&[], SystemTime::UNIX_EPOCH, None));
    assert_eq!(shown(&status).state.as_deref(), Some("done"));
}
