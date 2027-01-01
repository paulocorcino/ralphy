//! Cursor's update can make `cursor-agent` start Grok Build. A Cursor console is
//! then refused, before the daemon writes in the repo or starts the program.

use std::time::Instant;

use ralphy_daemon::{registry, router};

use crate::page;

#[tokio::test]
async fn a_cursor_console_is_refused_when_cursor_agent_is_grok_build() {
    let dir = tempfile::tempdir().expect("a temp dir");
    std::fs::create_dir(dir.path().join(".git")).expect("a repo folder");
    let registry_path = dir.path().join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/groklab", &dir.path().to_string_lossy());
    registry::save_to(&store, &registry_path).expect("save the registry");
    super::point_launcher_at_test_child();
    std::env::set_var("SESSION_TEST_CHILD_VERSION", "grok 2.0.31 (x) [unified]");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a loopback port");
    let port = listener.local_addr().expect("the bound address").port();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let app = router(
        None,
        registry_path,
        dir.path().join("no-ui"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        ralphy_daemon::auth::AuthState::localhost(),
    );
    tokio::spawn(async move {
        let _keep_open = tx;
        axum::serve(listener, app).await.expect("serve the daemon");
    });

    let launch = serde_json::json!({ "repo": "owner/groklab", "agent": "cursor" });
    let refusal = page::refused(port, launch).await;

    let message = refusal["message"].as_str().unwrap_or_default();
    assert!(message.contains("starts Grok Build"), "{refusal}");
    assert!(
        !dir.path().join(".cursorindexingignore").exists(),
        "a refused launch writes nothing in the repo"
    );
}
