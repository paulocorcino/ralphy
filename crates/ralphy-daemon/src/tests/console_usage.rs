//! A console shows the tokens and cost of its vendor session, and no session
//! reply carries that session's id.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::peer::join::PeerJoin;
use crate::routes::{sessions_route, ConsoleUsageReader, ScanInputs, UsageFlight};
use crate::session::{console_spec, SessionId, SessionManager};
use crate::StorePaths;

const VENDOR: &str = "vendor-sess-r11-unique";

/// A Claude transcript of vendor session `session`: 1000 input and 200 output
/// tokens on a priced model.
fn transcript(projects: &Path, session: &str) {
    let line = "{\"requestId\":\"r1\",\"timestamp\":\"2099-07-10T10:00:00Z\",\
         \"message\":{\"id\":\"m1\",\"model\":\"claude-opus-4-8\",\
         \"usage\":{\"input_tokens\":1000,\"output_tokens\":200}}}\n";
    let file = projects.join("ws-a").join(format!("{session}.jsonl"));
    std::fs::create_dir_all(projects.join("ws-a")).expect("the workspace folder");
    std::fs::write(file, line).expect("the transcript");
}

/// Every vendor store under `root`; only the Claude one has files.
fn stores(root: &Path) -> StorePaths {
    StorePaths {
        claude_projects_dir: root.join("claude"),
        codex_dir: root.join("codex"),
        opencode_db: root.join("opencode.db"),
        kimi_dir: root.join("kimi"),
        kimi_code_dir: root.join("kimi-code"),
        copilot_db: root.join("copilot.db"),
        cursor_dir: root.join("cursor"),
        antigravity_root: root.join("agy"),
        telegram_config: root.join("telegram.toml"),
    }
}

/// A console whose hooks name vendor session `session`, once the daemon
/// has read that.
fn console_of(manager: &Arc<SessionManager>, dir: &Path, session: &str) -> SessionId {
    let files = crate::agent_state::StatusFiles::for_session(dir, 1);
    let status = files.status.clone();
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.status = Some(files);
    let (id, _att) = manager
        .spawn_attached(
            "owner/r".to_owned(),
            "claude".to_owned(),
            "agent".to_owned(),
            None,
            None,
            None,
            spec,
        )
        .expect("the platform shell must spawn");
    let line = format!(
        "{{\"event\":\"SessionStart\",\"session_id\":\"{session}\",\
         \"model\":\"claude-opus-4-8\",\"ts\":\"t0\"}}\n"
    );
    std::fs::write(&status, line).expect("the status line");
    let deadline = Instant::now() + Duration::from_secs(20);
    while manager.vendor_session(id).is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(manager.vendor_session(id).as_deref(), Some(session));
    id
}

/// The `/api/sessions` body of this daemon alone, with transcripts under `root`.
async fn sessions_body(manager: &Arc<SessionManager>, root: &Path) -> serde_json::Value {
    let reader = ConsoleUsageReader {
        inputs: ScanInputs {
            usage_dir: root.join("usage"),
            stores: stores(root),
            registry_path: root.join("repos.toml"),
            memo: Arc::default(),
        },
        flight: Arc::new(UsageFlight::new(Duration::ZERO)),
        prices: ralphy_pricing::PriceTable::defaults,
    };
    let response = sessions_route(
        Arc::clone(manager),
        Arc::new(PeerJoin::new(root.join("peers"))),
        (None, "windows".to_owned()),
        true,
        reader,
    )
    .await;
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("the sessions body");
    serde_json::from_slice(&bytes).expect("a session list")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_console_shows_its_tokens_and_cost_when_its_session_id_matches() {
    let root = tempfile::tempdir().expect("temp dir");
    transcript(&root.path().join("claude"), VENDOR);
    let manager = Arc::new(SessionManager::new());
    let id = console_of(&manager, root.path(), VENDOR);
    let body = sessions_body(&manager, root.path()).await;
    let usage = &body[0]["usage"];
    assert_eq!(usage["tokens"]["input"], 1000, "{body}");
    assert_eq!(usage["tokens"]["output"], 200, "{body}");
    let cost = usage["cost_usd"]
        .as_f64()
        .expect("a priced model has a cost");
    assert!(cost > 0.0, "{body}");
    manager.close(id);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_console_with_no_matching_records_has_no_usage() {
    let root = tempfile::tempdir().expect("temp dir");
    transcript(&root.path().join("claude"), VENDOR);
    let manager = Arc::new(SessionManager::new());
    let id = console_of(&manager, root.path(), "vendor-sess-r11-other");
    let body = sessions_body(&manager, root.path()).await;
    assert_eq!(body.as_array().map(Vec::len), Some(1), "{body}");
    assert!(body[0].get("usage").is_none(), "{body}");
    manager.close(id);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_sessions_reply_with_usage_carries_the_vendor_session_id() {
    let root = tempfile::tempdir().expect("temp dir");
    transcript(&root.path().join("claude"), VENDOR);
    let manager = Arc::new(SessionManager::new());
    let id = console_of(&manager, root.path(), VENDOR);
    let body = sessions_body(&manager, root.path()).await;
    assert!(body[0].get("usage").is_some(), "{body}");
    assert!(!body.to_string().contains(VENDOR), "{body}");
    manager.close(id);
}
