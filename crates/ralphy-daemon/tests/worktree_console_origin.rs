//! A console of a registered repo records the trees it makes (ADR-0100 D5,
//! D6): once it closes, a tree it made outside the primary is a
//! `worktree-outside` request on `GET /api/attention`, naming the path.
//!
//! One live loopback daemon with its worktree upkeep started. The stand-in
//! for `ralphy` is `command_test_child` (`RALPHY_EXE_OVERRIDE`): it prints the
//! reply `origin end` gives for a tree made beside the repo
//! (`RALPHY_TEST_STDOUT_LINE`), so no git runs. The console's program is
//! `session_test_child`. The environment is process-global: nextest runs each
//! test in its own process.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

#[path = "support/golden.rs"]
mod golden;
#[path = "support/page.rs"]
pub mod page;

use std::time::{Duration, Instant};

use ralphy_daemon::protocol::{self, Frame};
use ralphy_daemon::{registry, router};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::Message;

const SLUG: &str = "owner/worktrees";
/// The tree the console "made" beside the repo, as `origin end` names it.
const SIBLING: &str = "/work/worktrees-sibling";

/// The status and the body of the reply to `method path`.
async fn http(port: u16, method: &str, path: &str) -> (u16, String) {
    let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to the daemon");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    sock.write_all(request.as_bytes())
        .await
        .expect("send the request");
    let mut raw = String::new();
    sock.read_to_string(&mut raw).await.expect("read the reply");
    let status = raw
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();
    let body = raw.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    (status, body.to_owned())
}

/// The id of the console whose first frame is its `session-open`.
async fn opened(console: &mut page::Channel) -> u64 {
    let first = tokio::time::timeout(Duration::from_secs(10), console.next())
        .await
        .expect("the daemon opens the console within 10 s")
        .expect("the console channel yields a frame")
        .expect("the page socket reads");
    let bytes = if let Message::Binary(bytes) = first {
        Ok(bytes)
    } else {
        Err(format!(
            "the first message of a console is a frame: {first:?}"
        ))
    }
    .expect("this test needs a frame");
    let open = match protocol::decode(&bytes) {
        Ok(Frame::Command(open)) if open.verb == "session-open" => Ok(open),
        other => Err(format!(
            "the first frame of a console is session-open: {other:?}"
        )),
    }
    .expect("this test needs the session-open frame");
    open.payload
        .get("session")
        .and_then(serde_json::Value::as_u64)
        .expect("session-open names the session")
}

/// The attention list once it holds a request, or a panic after 10 s.
async fn first_request(port: u16) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let (status, body) = http(port, "GET", "/api/attention").await;
        let reply: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        if status == 200
            && reply
                .get("requests")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|r| !r.is_empty())
        {
            return reply;
        }
        assert!(
            Instant::now() < deadline,
            "no request within 10 s: {status} {body}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_tree_left_outside_by_a_console_is_an_attention_notice() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let store = dir.path().join("store");
    std::fs::create_dir_all(&store).expect("create the store");
    std::env::set_var("RALPHY_DAEMON_DIR", &store);
    std::env::set_var(
        "RALPHY_DAEMON_AGENT_OVERRIDE",
        env!("CARGO_BIN_EXE_session_test_child"),
    );
    std::env::set_var(
        "RALPHY_EXE_OVERRIDE",
        env!("CARGO_BIN_EXE_command_test_child"),
    );
    let reply = serde_json::json!({
        "trees": [{ "path": SIBLING, "outside_root": true, "vendor": "claude" }],
        "removed": [], "pruned": [], "kept": [], "refused": [], "branches_kept": [],
    });
    std::env::set_var("RALPHY_TEST_STDOUT_LINE", reply.to_string());
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).expect("create the repo");
    let registry_path = dir.path().join("repos.toml");
    let mut reg = registry::RegistryStore::default();
    reg.upsert(SLUG, &repo.to_string_lossy());
    registry::save_to(&reg, &registry_path).expect("save the registry");

    ralphy_daemon::worktree_gc::start(registry_path.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a port");
    let port = listener.local_addr().expect("a bound address").port();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let app = router(
        None,
        registry_path,
        std::path::PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        ralphy_daemon::auth::AuthState::localhost(),
    );
    tokio::spawn(async move {
        let _keep = tx;
        axum::serve(listener, app).await.expect("the daemon serves");
    });

    let mut console = page::console(port, serde_json::json!({ "repo": SLUG, "console": 1 })).await;
    let id = opened(&mut console).await;
    let (status, _) = http(port, "POST", &format!("/api/sessions/close?id={id}")).await;
    assert_eq!(status, 200, "the console closes");

    let reply = first_request(port).await;
    let requests = reply["requests"].as_array().expect("an array");
    assert_eq!(requests.len(), 1, "{reply}");
    let request = &requests[0];
    assert_eq!(request["kind"], "worktree-outside", "{reply}");
    assert_eq!(request["detail"], SIBLING, "{reply}");
    assert_eq!(request["repo"], SLUG, "{reply}");
    assert_eq!(request["dismissable"], true, "{reply}");
    golden::check(
        "api-attention--worktree",
        reply,
        &["/requests/0/id", "/requests/0/since"],
    );
}
