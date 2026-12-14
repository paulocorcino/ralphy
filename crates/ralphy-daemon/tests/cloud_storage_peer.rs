//! `POST /api/cloud-storage/connect {"daemon_id"}` for a peer: the daemon the
//! page talks to sends the connect to that peer's daemon and passes its
//! connection on, so the peer runs the flow and keeps its own token
//! (docs/adr/0103 D6).
//!
//! The local daemon runs in-process on loopback with no storage provider; the
//! peer is a fake axum server on a free port that counts its connects.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use axum::routing::post;
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::peer::{self, PeerDescriptor, PEER_PROTOCOL_VERSION};
use ralphy_daemon::router;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LOCAL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
const TOKEN: &str = "peer-token";

fn identity(id: &str) -> Identity {
    Identity {
        id: id.parse().expect("a daemon id"),
        name: "daemon".to_owned(),
        avatar: "🐙".to_owned(),
    }
}

fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// Serve `app` on a free loopback port. Returns the port.
async fn listen(app: axum::Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind a port");
    let port = listener.local_addr().expect("a bound address").port();
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("the server serves");
    });
    port
}

/// The local daemon over the store `home`, with no storage provider.
async fn serve_local(home: &Path) -> u16 {
    let app = router(
        Some(identity(LOCAL_ID)),
        home.join("repos.toml"),
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        shutdown(),
        AuthState::localhost(),
    );
    listen(app).await
}

/// A fake peer whose connect gives a code, and counts its connects.
async fn connecting_peer() -> (u16, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let app = axum::Router::new().route(
        "/api/cloud-storage/connect",
        post(move || {
            count.fetch_add(1, Ordering::SeqCst);
            async move {
                axum::Json(serde_json::json!({
                    "state": "waiting",
                    "user_code": "PEER-CODE",
                    "verify_url": "https://example.test/device",
                    "expires_at": "2026-12-14T12:00:00Z",
                }))
            }
        }),
    );
    (listen(app).await, asked)
}

/// Announce the peer at `port` to the daemon of `home`.
fn announce(home: &Path, port: u16) {
    let d = PeerDescriptor {
        daemon_id: PEER_ID.to_owned(),
        name: "peer".to_owned(),
        avatar: "🐙".to_owned(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: "Linux".to_owned(),
        os: String::new(),
        token: TOKEN.to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    };
    peer::write_descriptor(home, &d).expect("announce the peer");
}

/// The status line and body of `POST <path>` with `body` on the daemon at `port`.
async fn post_json(port: u16, path: &str, body: &str) -> (String, String) {
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to the daemon");
    sock.write_all(request.as_bytes())
        .await
        .expect("send the request");
    let mut raw = String::new();
    sock.read_to_string(&mut raw).await.expect("read the reply");
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.lines().next().unwrap_or_default().to_owned();
    (status, body.to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_connect_runs_on_the_peer() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let home = dir.path().join("local");
    std::fs::create_dir_all(&home).expect("create the daemon folder");
    let (peer_port, asked) = connecting_peer().await;
    announce(&home, peer_port);
    let local = serve_local(&home).await;

    let body = format!(r#"{{"daemon_id":"{PEER_ID}"}}"#);
    let (status, reply) = post_json(local, "/api/cloud-storage/connect", &body).await;

    assert!(status.starts_with("HTTP/1.1 200"), "{status} {reply}");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("a JSON reply");
    assert_eq!(reply["state"], "waiting", "{reply}");
    assert_eq!(reply["user_code"], "PEER-CODE", "the code is the peer's");
    assert_eq!(
        asked.load(Ordering::SeqCst),
        1,
        "the peer ran the connect once"
    );
}
