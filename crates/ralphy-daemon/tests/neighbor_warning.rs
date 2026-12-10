//! `GET /api/security/state` tells an open daemon that it has a neighbor, and
//! the daemon logs that once.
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
use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use ralphy_daemon::auth::{AuthPolicy, AuthState, RevokedLogins, SessionAuth};
use ralphy_daemon::identity::Identity;
use ralphy_daemon::{epoch, neighbors, router_with_neighbor_ports, totp, StorePaths};
use tower::ServiceExt;

const A_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const B_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

/// An auth state whose policy asks the browser for a login; the bearer is `tok`.
fn login_auth() -> Arc<AuthState> {
    let session_epoch = epoch::SessionEpoch::in_memory_detached();
    let policy = AuthPolicy::Session(Arc::new(SessionAuth {
        token: "tok".to_owned(),
        totp: totp::Seed::from_bytes(b"12345678901234567890".to_vec()),
        password: None,
        epoch: session_epoch.clone(),
        revoked: RevokedLogins::default(),
    }));
    AuthState::fixed(policy, session_epoch)
}

fn daemon(
    (name, id): (&str, &str),
    store: &Path,
    auth: Arc<AuthState>,
    ports: Vec<u16>,
) -> axum::Router {
    let (tx, rx) = tokio::sync::watch::channel(false);
    let _kept = Box::leak(Box::new(tx));
    let identity = Identity {
        id: id.parse().expect("a test id"),
        name: name.to_owned(),
        avatar: "🦊".to_owned(),
    };
    router_with_neighbor_ports(
        Some(identity),
        store.join("repos.toml"),
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), rx),
        (auth, ports),
    )
}

async fn serve(app: axum::Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a test port binds");
    let port = listener.local_addr().expect("a bound address").port();
    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("the test daemon serves");
    });
    port
}

/// Daemon B, served; its port, for the search of daemon A.
async fn neighbor_b(store: &Path) -> u16 {
    serve(daemon(
        ("bravo", B_ID),
        store,
        AuthState::localhost(),
        Vec::new(),
    ))
    .await
}

/// The `neighbor_warning` of the security state of `app`.
async fn warning(app: &axum::Router) -> bool {
    let req = Request::builder()
        .uri("/api/security/state")
        .header("authorization", "Bearer tok")
        .body(Body::empty())
        .expect("a test request");
    let resp = app.clone().oneshot(req).await.expect("the router answers");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("a body").to_bytes();
    let reply: serde_json::Value = serde_json::from_slice(&body).expect("a JSON reply");
    reply
        .get("neighbor_warning")
        .and_then(serde_json::Value::as_bool)
        .expect("a neighbor_warning boolean")
}

fn set_store(dir: &Path) {
    std::env::set_var("RALPHY_DAEMON_DIR", dir);
}

#[tokio::test]
async fn an_open_daemon_with_a_neighbor_reports_the_warning() {
    let (a_store, b_store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    set_store(a_store.path());
    let b_port = neighbor_b(b_store.path()).await;
    let a = daemon(
        ("alpha", A_ID),
        a_store.path(),
        AuthState::localhost(),
        vec![b_port],
    );
    assert!(warning(&a).await);
}

#[tokio::test]
async fn a_daemon_with_a_login_reports_no_neighbor_warning() {
    let (a_store, b_store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    set_store(a_store.path());
    let b_port = neighbor_b(b_store.path()).await;
    let a = daemon(("alpha", A_ID), a_store.path(), login_auth(), vec![b_port]);
    assert!(!warning(&a).await);
}

#[tokio::test]
async fn an_open_daemon_alone_reports_no_neighbor_warning() {
    let a_store = tempfile::tempdir().unwrap();
    set_store(a_store.path());
    let a = daemon(
        ("alpha", A_ID),
        a_store.path(),
        AuthState::localhost(),
        Vec::new(),
    );
    assert!(!warning(&a).await);
}

#[test]
fn the_neighbor_warning_is_logged_once() {
    let watch = neighbors::NeighborWatch::default();
    let reads = [false, true, true, false, true];
    let noticed: Vec<bool> = reads.iter().map(|r| watch.noticed(*r)).collect();
    assert_eq!(noticed, [false, true, false, false, false]);
}

#[test]
fn the_neighbor_log_line_says_the_planned_words() {
    assert_eq!(
        neighbors::NEIGHBOR_LOG_LINE,
        "another account of this computer runs a Ralphy daemon; \
         this daemon has no login: turn it on in Security"
    );
}
