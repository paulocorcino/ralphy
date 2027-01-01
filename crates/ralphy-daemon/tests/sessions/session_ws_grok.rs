//! A Grok Build console starts only when its program is Grok Build: the daemon
//! refuses the Cursor CLI, whose two command names can still be on the computer.

use std::time::{Duration, Instant};

use ralphy_daemon::protocol::{self, Frame};
use ralphy_daemon::{registry, router};
use tokio_tungstenite::tungstenite::Message;

use crate::page;

/// A daemon whose Grok Build program prints `version`, and its port.
async fn serve(version: &str) -> (tempfile::TempDir, u16) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let registry_path = dir.path().join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert("owner/groklab", &dir.path().to_string_lossy());
    registry::save_to(&store, &registry_path).expect("save the registry");
    super::point_launcher_at_test_child();
    std::env::set_var("SESSION_TEST_CHILD_VERSION", version);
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
    (dir, port)
}

fn launch() -> serde_json::Value {
    serde_json::json!({ "repo": "owner/groklab", "agent": "grok" })
}

#[tokio::test]
async fn a_grok_console_is_refused_when_its_program_is_the_cursor_cli() {
    let (_dir, port) = serve("2026.07.16-899851b").await;
    let refusal = page::refused(port, launch()).await;
    let message = refusal["message"].as_str().unwrap_or_default();
    assert!(message.contains("Install Grok Build"), "{refusal}");
}

#[tokio::test]
async fn a_grok_console_opens_when_its_program_is_grok_build() {
    let (_dir, port) = serve("grok 2.0.31 (x) [unified]").await;
    let mut ws = page::console(port, launch()).await;
    let first = tokio::time::timeout(Duration::from_secs(10), ws.next())
        .await
        .expect("a first frame within 10s")
        .expect("the channel stays open")
        .expect("read the first frame");
    let open = protocol::decode(&first.into_data()).expect("a frame");
    assert!(
        matches!(&open, Frame::Command(c) if c.verb == "session-open"),
        "{open:?}"
    );
    let quit = protocol::encode(&Frame::Terminal {
        session: 1,
        data: b"quit\r".to_vec(),
    });
    ws.send(Message::Binary(quit.into())).await.expect("quit");
}
