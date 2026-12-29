//! The peer tunnel (ADR-0067 §2) against `command_test_child` standing in for
//! `ssh`: it records its argv to `RALPHY_TEST_ARGV_FILE`, then lives for
//! `RALPHY_TEST_SLEEP_MS`. Never a real SSH connection.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::peer::client::SelfRef;
use ralphy_daemon::peer::tunnel::{tunnels, Tunnels};
use ralphy_daemon::peer::{self, PeerDescriptor, TunnelSpec, PEER_PROTOCOL_VERSION};
use ralphy_daemon::{registry, router};
use tower::ServiceExt;

#[path = "../support/page.rs"]
pub mod page;

mod by_name;
mod fleet;
mod key_replacement;
mod peer_key;
mod renew;

/// The env seams below are process-wide; this keeps the file correct under
/// `cargo test` threads, not only under nextest's process per test.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Fixture {
    _dir: tempfile::TempDir,
    argv_log: PathBuf,
}

fn setup(sleep_ms: u64) -> Fixture {
    let dir = tempfile::tempdir().expect("create the temp dir");
    let argv_log = dir.path().join("argv.log");
    // The holder never kills, so a stand-in outlives its test. Run a copy: a
    // live image of `target/debug/command_test_child.exe` makes the next
    // cargo build that relinks it fail on Windows (os error 5).
    let built = Path::new(env!("CARGO_BIN_EXE_command_test_child"));
    let stand_in = dir.path().join(built.file_name().expect("a binary path"));
    std::fs::copy(built, &stand_in).expect("copy the stand-in binary");
    std::env::set_var("RALPHY_DAEMON_SSH_OVERRIDE", &stand_in);
    std::env::set_var("RALPHY_TEST_ARGV_FILE", &argv_log);
    std::env::set_var("RALPHY_TEST_EXIT_CODE", "0");
    std::env::remove_var("RALPHY_TEST_EXIT_UNLESS_ARGV");
    set_sleep(sleep_ms);
    Fixture {
        _dir: dir,
        argv_log,
    }
}

fn set_sleep(ms: u64) {
    std::env::set_var("RALPHY_TEST_SLEEP_MS", ms.to_string());
}

/// The tunnel the daemon holds for [`descriptor`]: its `local_name` is the
/// peer's name, as `PeerDescriptor::tunnel_spec` fills it.
fn spec(local_port: u16) -> TunnelSpec {
    TunnelSpec {
        destination: "svrapp".into(),
        peer_port: 7257,
        peer_socket: None,
        local_port,
        identity_file: None,
        uses_peer_key: false,
        local_name: Some("svrapp".into()),
    }
}

fn lines(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Poll `log` until it has `n` lines, or 5 s passed; returns what it has.
fn wait_lines(log: &Path, n: usize) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let got = lines(log);
        if got.len() >= n || Instant::now() > deadline {
            return got;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_dead(tunnels: &Tunnels, id: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while tunnels.is_alive(id) {
        assert!(Instant::now() < deadline, "the child for {id} never exited");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn a_tunnel_is_held_once_and_replaced_once_dead() {
    let _serial = SERIAL.lock().await;
    let fx = setup(60_000);
    let tunnels = Tunnels::new();

    assert!(tunnels.ensure("peer-a", &spec(7401)).unwrap());
    let got = wait_lines(&fx.argv_log, 1);
    assert_eq!(
        got,
        vec![
            "-N -L 127.0.0.1:7401:127.0.0.1:7257 -o BatchMode=yes -o StrictHostKeyChecking=yes \
             -o ConnectTimeout=15 -o ExitOnForwardFailure=yes \
             -o ServerAliveInterval=15 -o ServerAliveCountMax=3 -- svrapp"
        ]
    );
    assert!(
        !tunnels.ensure("peer-a", &spec(7401)).unwrap(),
        "a running tunnel is kept"
    );
    // Kept: it gives a wrong extra ssh time to start; nothing marks its absence.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(lines(&fx.argv_log).len(), 1, "no second ssh was started");

    set_sleep(0);
    assert!(tunnels.ensure("peer-b", &spec(7402)).unwrap());
    wait_dead(&tunnels, "peer-b");
    assert!(
        tunnels.ensure("peer-b", &spec(7402)).unwrap(),
        "an exited tunnel is replaced"
    );
    let got = wait_lines(&fx.argv_log, 3);
    let b: Vec<_> = got
        .iter()
        .filter(|l| l.contains("127.0.0.1:7402:"))
        .collect();
    assert_eq!(b.len(), 2, "got: {got:?}");
}

#[tokio::test]
async fn a_tunnel_with_the_mark_uses_the_key_in_use() {
    let _serial = SERIAL.lock().await;
    let fx = setup(0);
    let store = tempfile::tempdir().unwrap();
    std::env::set_var("RALPHY_DAEMON_DIR", store.path());
    let key = peer::key::key_path_in(store.path());
    std::fs::create_dir(store.path().join("ssh")).unwrap();
    std::fs::write(&key, "a key").unwrap();
    std::fs::write(key.with_extension("pub"), "ssh-ed25519 UEVFUg== me").unwrap();
    let marked = TunnelSpec {
        uses_peer_key: true,
        ..spec(7404)
    };
    assert!(Tunnels::new().ensure("peer-a", &marked).unwrap());
    let got = wait_lines(&fx.argv_log, 1);
    assert_eq!(
        got,
        [format!(
            "-N -L 127.0.0.1:7404:127.0.0.1:7257 -o BatchMode=no \
             -o PreferredAuthentications=publickey -o NumberOfPasswordPrompts=1 \
             -o IdentitiesOnly=yes -o AddKeysToAgent=no -o StrictHostKeyChecking=yes \
             -o ConnectTimeout=15 -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 \
             -o ServerAliveCountMax=3 -i {} -- svrapp",
            key.display()
        )]
    );

    // A pointer that does not read stops the tunnel with its reason.
    std::fs::write(store.path().join("ssh").join("peer-key.json"), "no").unwrap();
    let why = Tunnels::new().ensure("peer-a", &marked).unwrap_err();
    assert!(format!("{why:#}").contains("peer-key.json"), "{why:#}");
}

fn descriptor(id: &str, port: u16, tunnel: Option<TunnelSpec>) -> PeerDescriptor {
    PeerDescriptor {
        daemon_id: id.to_owned(),
        name: "svrapp".to_owned(),
        avatar: "🐙".to_owned(),
        address: "127.0.0.1".to_owned(),
        port,
        environment: "Linux".to_owned(),
        os: String::new(),
        token: "peer-token".to_owned(),
        protocol_version: PEER_PROTOCOL_VERSION,
        nudge: None,
        tunnel,
    }
}

#[tokio::test]
async fn ensure_all_skips_a_peer_without_a_tunnel_and_one_on_our_port() {
    let _serial = SERIAL.lock().await;
    let fx = setup(0);
    let tunnels = Tunnels::new();
    let me = SelfRef {
        port: 7399,
        daemon_id: "01LOCAL",
    };
    tunnels.ensure_all(
        &[
            descriptor("01PLAIN", 7400, None),
            descriptor("01SELF", 7399, Some(spec(7399))),
            descriptor("01TUN", 7403, Some(spec(7403))),
        ],
        me,
    );
    wait_lines(&fx.argv_log, 1);
    // Kept: it gives a wrong extra ssh time to start; nothing marks its absence.
    std::thread::sleep(Duration::from_millis(500));
    let got = lines(&fx.argv_log);
    assert_eq!(got.len(), 1, "got: {got:?}");
    assert!(got[0].contains("127.0.0.1:7403:"), "got: {got:?}");
}

const LOCAL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB0";
const TUNNEL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
const COLLIDING_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB2";
const NUDGE_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB3";

fn app(id: &str, store: &Path, auth: Arc<AuthState>) -> axum::Router {
    let registry_path = store.join("repos.toml");
    let mut repos = registry::RegistryStore::default();
    repos.upsert("owner/repo", &store.to_string_lossy());
    registry::save_to(&repos, &registry_path).expect("save the registry");
    let (tx, rx) = tokio::sync::watch::channel(false);
    let _kept = Box::leak(Box::new(tx));
    router(
        Some(Identity {
            id: id.parse().expect("parse the peer id"),
            name: "svrapp".to_owned(),
            avatar: "🐙".to_owned(),
        }),
        registry_path,
        PathBuf::from("does-not-exist"),
        ralphy_daemon::StorePaths::default(),
        Instant::now(),
        rx,
        auth,
    )
}

async fn call(app: &axum::Router, method: &str, uri: &str) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .expect("build the request");
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let body = resp
        .into_body()
        .collect()
        .await
        .expect("read the response body")
        .to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or_default())
}

fn peer_row(fleet: &serde_json::Value, id: &str) -> serde_json::Value {
    fleet["peers"]
        .as_array()
        .expect("read the peers list")
        .iter()
        .find(|p| p["daemon_id"] == id)
        .cloned()
        .ok_or_else(|| format!("no peer {id} in {fleet}"))
        .expect("this test needs the value")
}

/// A loopback port with nothing listening on it.
fn closed_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    l.local_addr().expect("read the bound address").port()
}

const PAIRED_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB4";

fn description(token: &str) -> peer::DaemonDescription {
    peer::DaemonDescription {
        daemon_id: Some(PAIRED_ID.to_owned()),
        name: Some("svrapp".to_owned()),
        avatar: Some("🐙".to_owned()),
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: true,
        running: true,
        open_consoles: Some(0),
        socket: None,
        token: Some(token.to_owned()),
    }
}

#[tokio::test]
async fn a_paired_descriptor_is_reachable_through_its_local_port() {
    let _serial = SERIAL.lock().await;
    let _fx = setup(60_000);
    let peer_store = tempfile::tempdir().unwrap();
    let peer_app = app(
        PAIRED_ID,
        peer_store.path(),
        AuthState::fixed(
            AuthPolicy::Bearer("peer-tok".to_owned()),
            SessionEpoch::in_memory_detached(),
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let serving = tokio::spawn(async move {
        axum::serve(listener, peer_app).await.unwrap();
    });

    let store = tempfile::tempdir().unwrap();
    let paired = peer::paired_descriptor(&description("peer-tok"), "svrapp", port, None).unwrap();
    assert_eq!(paired.tunnel.as_ref().unwrap().peer_port, 7257);
    peer::write_descriptor(store.path(), &paired).unwrap();
    let local = app(LOCAL_ID, store.path(), AuthState::localhost());
    let (status, fleet) = call(&local, "GET", "/api/fleet").await;
    assert_eq!(status, StatusCode::OK);
    let row = peer_row(&fleet, PAIRED_ID);
    assert_eq!(row["state"], "reachable", "got: {row}");

    let wrong = peer::paired_descriptor(&description("wrong"), "svrapp", port, None).unwrap();
    peer::write_descriptor(store.path(), &wrong).unwrap();
    let (_, fleet) = call(&local, "GET", "/api/fleet").await;
    let row = peer_row(&fleet, PAIRED_ID);
    assert_ne!(row["state"], "reachable", "a wrong token: {row}");
    serving.abort();
}
