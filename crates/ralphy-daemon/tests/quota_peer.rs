//! `GET /api/quota?repo=<repo key>` for a project of a peer daemon: the daemon
//! the page talks to asks only that peer, on `?local=1`, and passes its reply
//! on; a peer that does not answer, or has no such route, gives no reading
//! (docs/adr/0098 D1, D6, D7).
//!
//! The daemons run in-process on loopback, each over its own store. A stored
//! reading is written to `quota-readings.json` before a daemon starts. The
//! `ralphy` command is `command_test_child`: no vendor CLI runs. A fake peer
//! is an axum server on a free port.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::routing::get;
use jiff::{SignedDuration, Timestamp};
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::peer::{self, PeerDescriptor, PEER_PROTOCOL_VERSION};
use ralphy_daemon::{registry, router};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LOCAL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
const OTHER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAX";
const SLUG: &str = "owner/quota";
const TOKEN: &str = "peer-token";

/// A `ralphy quota read` that fails, so a read that runs changes no reading.
const FAILED_LINE: &str = r#"{"status":"failed","agent":"codex","reason":"no_answer"}"#;

/// A Codex reading as `ralphy quota read codex --format json` prints it.
const CODEX_LINE: &str = concat!(
    r#"{"status":"ok","agent":"codex","limits":["#,
    r#"{"group":null,"window":"weekly","minutes":10080,"used_percent":55.0,"#,
    r#""resets_at":null}]}"#
);

/// The process-wide store and `ralphy` stand-in, whose read prints `line`.
fn prepare_environment(dir: &Path, line: &str) {
    let store = dir.join("store");
    std::fs::create_dir_all(&store).expect("create the store");
    std::env::set_var("RALPHY_DAEMON_DIR", &store);
    std::env::set_var(
        "RALPHY_EXE_OVERRIDE",
        env!("CARGO_BIN_EXE_command_test_child"),
    );
    std::env::set_var("RALPHY_TEST_QUOTA_LINE", line);
}

/// A daemon folder under `dir` whose registry holds `SLUG`.
fn home(dir: &Path, name: &str) -> PathBuf {
    let home = dir.join(name);
    std::fs::create_dir_all(&home).expect("create the daemon folder");
    let mut reg = registry::RegistryStore::default();
    reg.upsert(SLUG, &home.to_string_lossy());
    registry::save_to(&reg, &home.join("repos.toml")).expect("save the registry");
    home
}

/// A Codex reading of `percent` taken a minute ago, stored in `home`.
fn store_reading(home: &Path, percent: f64) {
    let now = Timestamp::now();
    let taken_at = now - SignedDuration::from_secs(60);
    let resets_at = now + SignedDuration::from_hours(72);
    let file = serde_json::json!({
        "version": 1,
        "agents": {"codex": {
            "taken_at": taken_at.to_string(),
            "limits": [{"group": null, "window": "weekly", "minutes": 10080,
                        "used_percent": percent, "resets_at": resets_at.to_string()}],
        }},
    });
    std::fs::write(home.join("quota-readings.json"), file.to_string())
        .expect("write the stored reading");
}

fn identity(id: &str) -> Identity {
    Identity {
        id: id.parse().expect("a daemon id"),
        name: "daemon".to_owned(),
        avatar: "🐙".to_owned(),
    }
}

/// A daemon in-process over the registry in `home`. Returns its port.
async fn serve(home: &Path, id: &str, auth: Arc<AuthState>) -> u16 {
    let app = router(
        Some(identity(id)),
        home.join("repos.toml"),
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        shutdown(),
        auth,
    );
    listen(app).await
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

/// The peer daemon `id`, with a bearer token, over the registry in `home`.
async fn serve_peer(home: &Path, id: &str) -> u16 {
    let auth = AuthState::fixed(
        AuthPolicy::Bearer(TOKEN.to_owned()),
        SessionEpoch::in_memory_detached(),
    );
    serve(home, id, auth).await
}

/// Announce the peer `id` at `port` to the daemon of `home`.
fn announce(home: &Path, id: &str, port: u16) {
    let d = PeerDescriptor {
        daemon_id: id.to_owned(),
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

/// The JSON reply of `GET <path>` on the daemon at `port`.
async fn quota(port: u16, path: &str) -> serde_json::Value {
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    let mut sock = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect to the daemon");
    sock.write_all(request.as_bytes())
        .await
        .expect("send the request");
    let mut raw = String::new();
    sock.read_to_string(&mut raw).await.expect("read the reply");
    assert!(raw.starts_with("HTTP/1.1 200"), "{raw}");
    let body = raw.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    serde_json::from_str(body).expect("a JSON reply")
}

/// The reply for the peer's project, through the daemon at `port`.
async fn peer_project(port: u16, peer_id: &str) -> serde_json::Value {
    quota(port, &format!("/api/quota?repo={peer_id}/{SLUG}")).await
}

fn codex(reply: &serde_json::Value) -> serde_json::Value {
    reply["agents"]
        .as_array()
        .and_then(|agents| agents.iter().find(|a| a["agent"] == "codex"))
        .cloned()
        .unwrap_or_default()
}

fn codex_percent(reply: &serde_json::Value) -> serde_json::Value {
    codex(reply)
        .pointer("/reading/ring/percent")
        .cloned()
        .unwrap_or_default()
}

fn no_reading() -> serde_json::Value {
    serde_json::json!({"enabled": true, "agents": []})
}

/// A fake peer that answers `/api/quota` with `reply` and counts the requests.
async fn counting_peer(reply: serde_json::Value) -> (u16, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let app = axum::Router::new().route(
        "/api/quota",
        get(move || {
            count.fetch_add(1, Ordering::SeqCst);
            let reply = reply.clone();
            async move { axum::Json(reply) }
        }),
    );
    (listen(app).await, asked)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_project_shows_the_peer_reading() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), FAILED_LINE);
    let peer_home = home(dir.path(), "peer");
    let local_home = home(dir.path(), "local");
    store_reading(&peer_home, 70.0);
    store_reading(&local_home, 40.0);
    let peer_port = serve_peer(&peer_home, PEER_ID).await;
    announce(&local_home, PEER_ID, peer_port);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let own = quota(local_port, "/api/quota?local=1").await;
    let peer = peer_project(local_port, PEER_ID).await;

    assert_eq!(codex_percent(&own), 40, "this daemon's reading: {own}");
    assert_eq!(codex_percent(&peer), 70, "the peer's reading: {peer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_silent_peer_gives_no_reading() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), FAILED_LINE);
    let local_home = home(dir.path(), "local");
    store_reading(&local_home, 40.0);
    let silent = axum::Router::new().route(
        "/api/quota",
        get(|| async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            axum::Json(serde_json::json!({"enabled": true, "agents": []}))
        }),
    );
    announce(&local_home, PEER_ID, listen(silent).await);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let own = quota(local_port, "/api/quota?local=1").await;
    let asked = Instant::now();
    let peer = peer_project(local_port, PEER_ID).await;
    let answered_in = asked.elapsed();

    assert_eq!(codex_percent(&own), 40, "this daemon has a reading: {own}");
    assert_eq!(peer, no_reading());
    assert!(answered_in < Duration::from_secs(4), "{answered_in:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_peer_without_the_quota_route_gives_no_reading() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), FAILED_LINE);
    let local_home = home(dir.path(), "local");
    store_reading(&local_home, 40.0);
    let older = axum::Router::new().fallback(|| async {
        let body = serde_json::json!({"enabled": true, "agents": [{"agent": "codex"}]});
        (StatusCode::NOT_FOUND, axum::Json(body))
    });
    announce(&local_home, PEER_ID, listen(older).await);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let own = quota(local_port, "/api/quota?local=1").await;
    let peer = peer_project(local_port, PEER_ID).await;

    assert_eq!(codex_percent(&own), 40, "this daemon has a reading: {own}");
    assert_eq!(peer, no_reading());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_the_peer_that_holds_the_project_is_asked() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), FAILED_LINE);
    let local_home = home(dir.path(), "local");
    let holder_reply = serde_json::json!({"enabled": true, "agents": [
        {"agent": "codex", "reading_now": true, "reading": null}]});
    let (holder_port, holder_asked) = counting_peer(holder_reply.clone()).await;
    let (other_port, other_asked) = counting_peer(no_reading()).await;
    // The holder sorts last in the peer store, so "the first peer" is the other.
    announce(&local_home, OTHER_ID, holder_port);
    announce(&local_home, PEER_ID, other_port);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let reply = peer_project(local_port, OTHER_ID).await;

    assert_eq!(reply, holder_reply, "the holder's reply is passed on");
    assert_eq!(holder_asked.load(Ordering::SeqCst), 1);
    assert_eq!(other_asked.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_local_quota_request_is_interest_on_that_daemon() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), CODEX_LINE);
    let peer_home = home(dir.path(), "peer");
    let local_home = home(dir.path(), "local");
    let peer_port = serve_peer(&peer_home, PEER_ID).await;
    announce(&local_home, PEER_ID, peer_port);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let first = peer_project(local_port, PEER_ID).await;
    let stored = peer_home.join("quota-readings.json");
    let deadline = Instant::now() + Duration::from_secs(30);
    while !stored.is_file() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    assert_eq!(
        codex(&first)["reading_now"],
        true,
        "the peer reads: {first}"
    );
    assert!(stored.is_file(), "the peer read Codex and stored it");
    assert!(
        !local_home.join("quota-readings.json").exists(),
        "the daemon that passed the request on read nothing"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_this_daemon_quota_off_a_peer_project_shows_the_peer_reading() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), FAILED_LINE);
    let peer_home = home(dir.path(), "peer");
    let local_home = home(dir.path(), "local");
    store_reading(&peer_home, 70.0);
    std::fs::write(local_home.join("daemon.toml"), "plan_quota = false\n")
        .expect("turn the local plan quota off");
    let peer_port = serve_peer(&peer_home, PEER_ID).await;
    announce(&local_home, PEER_ID, peer_port);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let own = quota(local_port, "/api/quota?local=1").await;
    let peer = peer_project(local_port, PEER_ID).await;

    assert_eq!(own["enabled"], false, "this daemon's quota is off: {own}");
    assert_eq!(codex_percent(&peer), 70, "the peer's reading: {peer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_badly_shaped_peer_reading_gives_no_reading() {
    let dir = tempfile::tempdir().expect("a temp dir");
    prepare_environment(dir.path(), FAILED_LINE);
    let local_home = home(dir.path(), "local");
    let bad = serde_json::json!({"enabled": true, "agents": [
        {"agent": "codex", "reading_now": false, "reading": {}}]});
    let (peer_port, _) = counting_peer(bad).await;
    announce(&local_home, PEER_ID, peer_port);
    let local_port = serve(&local_home, LOCAL_ID, AuthState::localhost()).await;

    let peer = peer_project(local_port, PEER_ID).await;

    assert_eq!(peer, no_reading());
}
