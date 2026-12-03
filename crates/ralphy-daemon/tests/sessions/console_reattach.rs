//! Reattach/close parity for console-kind sessions (issue #193): the tmux
//! model proven for agent sessions by `session_persistence.rs` must hold
//! identically for a `console: 1` session. A page socket opens a `console`
//! channel that launches the session, types a marker, drops its socket, then a
//! new page socket reattaches by id — the
//! REPLAYED scrollback must carry the marker, live streaming must resume,
//! and close must remove it from `GET /api/sessions`.

use std::time::Duration;

use ralphy_daemon::protocol::{self, Frame};
use ralphy_daemon::{registry, router};
use ralphy_pty::{CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::Message;

use crate::page::{self, Channel as Ws};

/// Encode a terminal keystroke frame the way the browser would.
pub(super) fn terminal(data: &[u8]) -> Message {
    Message::Binary(
        protocol::encode(&Frame::Terminal {
            session: 1,
            data: data.to_vec(),
        })
        .into(),
    )
}

/// Read decoded terminal output until `needle` appears (or 10s). When
/// `answer_cursor`, plays the terminal emulator by answering the `ConPTY`
/// startup `ESC[6n` so the child unblocks on Windows. On a REATTACH the
/// child is already past startup and the replayed scrollback carries that
/// startup `ESC[6n` as history — re-answering it would inject a stray
/// `ESC[1;1R` into the child's stdin — so callers pass `false` there.
pub(super) async fn read_until(ws: &mut Ws, needle: &str, answer_cursor: bool) -> String {
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut acc = String::new();
        while let Some(msg) = ws.next().await {
            let bytes = match msg.expect("read the next frame") {
                Message::Binary(b) => b,
                Message::Text(_)
                | Message::Ping(_)
                | Message::Pong(_)
                | Message::Close(_)
                | Message::Frame(_) => continue,
            };
            if let Ok(Frame::Terminal { data, .. }) = protocol::decode(&bytes) {
                if answer_cursor
                    && data
                        .windows(CURSOR_POSITION_REQUEST.len())
                        .any(|w| w == CURSOR_POSITION_REQUEST)
                {
                    ws.send(terminal(CURSOR_POSITION_REPLY))
                        .await
                        .expect("send the frame");
                }
                acc.push_str(&String::from_utf8_lossy(&data));
                if acc.contains(needle) {
                    return acc;
                }
            }
        }
        acc
    })
    .await
    .map_err(|elapsed| format!("timed out (10s) waiting for {needle:?} ({elapsed})"))
    .expect("this test needs the call to succeed")
}

/// A raw HTTP/1.1 request over a fresh `TcpStream` against the live
/// `axum::serve` listener. Copied from `session_persistence.rs`'s
/// `http_request` helper (no general HTTP client among the crate's dev-deps).
pub(super) async fn http_request(port: u16, method: &str, path: &str) -> (u16, String) {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to the test server");
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
        Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .expect("send the request");
    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .await
        .expect("read the response");
    let text = String::from_utf8_lossy(&buf).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map_or_default(|(_, b)| b.to_owned());
    (status, body)
}

/// Reattach by id on a new page socket, retrying briefly while the daemon
/// refuses: a just-dropped socket's server bridge clears the single-writer slot
/// a hair after the client observes the close, so an immediate reattach can race
/// it. A browser would retry the same way. An accepted reattach opens with
/// `session-open`, which is read here; a refused one ends the channel with no
/// frame.
async fn reattach(port: u16, id: u64, repo: &str) -> Ws {
    let found = async {
        for _ in 0..40 {
            let mut channel =
                page::console(port, serde_json::json!({ "id": id, "repo": repo })).await;
            while let Some(Ok(message)) = channel.next().await {
                if let Message::Binary(bytes) = message {
                    let open = protocol::decode(&bytes).expect("a well-formed frame");
                    assert!(
                        matches!(&open, Frame::Command(c) if c.verb == "session-open"),
                        "the first frame of a reattach is session-open: {open:?}"
                    );
                    return Some(channel);
                }
                if matches!(message, Message::Close(_)) {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        None
    }
    .await;
    found
        .ok_or_else(|| format!("reattach to session {id} never succeeded within 2s"))
        .expect("this test needs the value")
}

#[tokio::test]
async fn console_session_reattaches_with_scrollback_then_closes() {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    let mut store = registry::RegistryStore::default();
    let slug = "path-console";
    store.upsert(slug, &dir.path().to_string_lossy());
    registry::save_to(&store, &registry_path).unwrap();

    super::point_launcher_at_test_child();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (_tx, rx) = tokio::sync::watch::channel(false);
    let app = router(
        None,
        registry_path.clone(),
        std::path::PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        std::time::Instant::now(),
        rx,
        ralphy_daemon::auth::AuthState::localhost(),
    );
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    // ws1: launch a console session, type a marker, read it echoed, then DROP
    // the socket.
    let mut ws1 = page::console(port, serde_json::json!({ "console": 1, "repo": slug })).await;
    ws1.send(terminal(b"console-marker\r")).await.unwrap();
    read_until(&mut ws1, "GOT:console-marker", true).await;
    ws1.close(None).await.unwrap();
    drop(ws1);

    // The session must OUTLIVE the socket: the child is alive, so the list
    // still carries it, with its console identity.
    let (status, body) = http_request(port, "GET", "/api/sessions").await;
    assert_eq!(status, 200, "GET /api/sessions body:\n{body}");
    let list: serde_json::Value = serde_json::from_str(&body).expect("sessions JSON");
    let arr = list.as_array().expect("sessions is an array");
    assert_eq!(
        arr.len(),
        1,
        "the dropped console session must still be listed: {body}"
    );
    let entry = &arr[0];
    assert_eq!(entry["kind"], "console", "listed session's kind is console");
    assert_eq!(
        entry["agent"], "console",
        "listed session's agent label is console"
    );
    assert_eq!(entry["repo"], slug, "listed session carries its repo slug");
    let id = entry["id"].as_u64().expect("session id");

    // ws2: reattach by id. The FIRST thing we must see is the REPLAYED
    // scrollback containing the marker typed on ws1 (proves the ring
    // survived the detach).
    assert!(store.rekey(slug, "owner/console-repo"));
    registry::save_to(&store, &registry_path).unwrap();
    for path in ["/api/sessions", "/api/sessions?local=1"] {
        let (status, body) = http_request(port, "GET", path).await;
        assert_eq!(status, 200);
        let rows: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(rows[0]["repo"], "owner/console-repo");
        assert_eq!(rows[0]["id"], id);
    }
    let (status, _) = http_request(
        port,
        "POST",
        &format!("/api/sessions/close?id={id}&repo=unrelated"),
    )
    .await;
    assert_eq!(status, 404);
    assert_refused_watch(port, id).await;
    for repo in [slug, "owner/console-repo"] {
        watch_marker(port, id, repo, "GOT:console-marker").await;
    }
    let mut ws2 = reattach(port, id, "owner/console-repo").await;
    read_until(&mut ws2, "GOT:console-marker", false).await;

    // Then LIVE streaming resumes: a freshly typed marker echoes back, which
    // is only possible if the child stayed alive across the detach/reattach.
    ws2.send(terminal(b"console-beta\r")).await.unwrap();
    read_until(&mut ws2, "GOT:console-beta", false).await;

    // Close removes it: 200, then the list no longer contains the id.
    let (status, body) = http_request(
        port,
        "POST",
        &format!("/api/sessions/close?id={id}&repo={slug}"),
    )
    .await;
    assert_eq!(status, 200, "close body:\n{body}");
    let (_, body) = http_request(port, "GET", "/api/sessions").await;
    assert!(
        !body.contains(&format!("\"id\":{id}")),
        "closed console session must be gone from the list; got:\n{body}"
    );
}

pub(super) async fn serve_registry(path: &std::path::Path, id: &str) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the fixture daemon starts");
    let port = listener
        .local_addr()
        .expect("the fixture daemon starts")
        .port();
    let (shutdown, rx) = tokio::sync::watch::channel(false);
    let app = router(
        Some(ralphy_daemon::identity::Identity {
            id: id.parse().expect("the fixture daemon starts"),
            name: "test".to_owned(),
            avatar: String::new(),
        }),
        path.to_path_buf(),
        std::path::PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        std::time::Instant::now(),
        rx,
        ralphy_daemon::auth::AuthState::localhost(),
    );
    tokio::spawn(async move {
        let _keep_alive = shutdown;
        axum::serve(listener, app)
            .await
            .expect("the fixture daemon starts");
    });
    port
}

async fn assert_refused_watch(port: u16, id: u64) {
    let mut wrong = page::console(
        port,
        serde_json::json!({
            "id": id, "repo": "unrelated", "watch": 1,
        }),
    )
    .await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(message) = wrong.next().await {
            assert!(!matches!(
                message.expect("the channel reads"),
                Message::Binary(_)
            ));
        }
    })
    .await
    .expect("the mismatched reattach ends");
    assert_eq!(wrong.closed_reason(), Some("refused"));
}

pub(super) async fn watch_marker(port: u16, id: u64, repo: &str, marker: &str) -> String {
    let mut watch = page::console(
        port,
        serde_json::json!({ "id": id, "repo": repo, "watch": 1 }),
    )
    .await;
    let output = read_until(&mut watch, marker, false).await;
    assert!(output.contains(marker), "watcher replay: {output:?}");
    watch.close(None).await.expect("close the watcher");
    output
}
