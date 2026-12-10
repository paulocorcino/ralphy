//! The neighbor routes of a shared host: each daemon tells its name, avatar and
//! port without a login, and lists the other daemons it finds on its ports.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::collections::BTreeSet;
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

#[path = "support/golden.rs"]
mod golden;

const A_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const B_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

/// An auth state whose policy asks the browser for a login.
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

fn identity(id: &str, name: &str) -> Identity {
    Identity {
        id: id.parse().expect("a test id"),
        name: name.to_owned(),
        avatar: "🦊".to_owned(),
    }
}

/// A daemon named `name` with its store in `store`, whose search asks `ports`.
fn daemon(name: &str, id: &str, store: &Path, ports: Vec<u16>) -> (axum::Router, Arc<AuthState>) {
    let (tx, rx) = tokio::sync::watch::channel(false);
    let _kept = Box::leak(Box::new(tx));
    let auth = login_auth();
    let app = router_with_neighbor_ports(
        Some(identity(id, name)),
        store.join("repos.toml"),
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), rx),
        (Arc::clone(&auth), ports),
    );
    (app, auth)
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

async fn get(app: &axum::Router, path: &str, header: Option<(&str, &str)>) -> (StatusCode, String) {
    let mut req = Request::builder().uri(path);
    if let Some((name, value)) = header {
        req = req.header(name, value);
    }
    let resp = app
        .clone()
        .oneshot(req.body(Body::empty()).expect("a test request"))
        .await
        .expect("the router answers");
    let status = resp.status();
    let body = resp.into_body().collect().await.expect("a body").to_bytes();
    (
        status,
        String::from_utf8(body.to_vec()).expect("a text body"),
    )
}

/// The `(name, port)` pairs of a `/api/neighbors` reply.
fn listed(body: &str) -> Vec<(String, u16)> {
    let reply: serde_json::Value = serde_json::from_str(body).expect("a JSON reply");
    let list = reply.get("neighbors").and_then(|l| l.as_array());
    list.expect("a neighbors array")
        .iter()
        .map(|n| {
            let port = n.get("port").and_then(serde_json::Value::as_u64);
            let port = u16::try_from(port.expect("a port")).expect("a port fits u16");
            let name = n.get("name").and_then(serde_json::Value::as_str);
            (name.expect("a name").to_owned(), port)
        })
        .collect()
}

/// Daemon B served on a test port, and daemon A whose search asks that port.
async fn a_and_b(a_store: &Path, b_store: &Path) -> (axum::Router, u16) {
    let (b, _) = daemon("bravo", B_ID, b_store, Vec::new());
    let b_port = serve(b).await;
    let (a, _) = daemon("alpha", A_ID, a_store, vec![b_port]);
    (a, b_port)
}

#[tokio::test]
async fn the_neighbor_route_answers_name_avatar_and_port_without_a_login() {
    let store = tempfile::tempdir().unwrap();
    let (app, auth) = daemon("alpha", A_ID, store.path(), Vec::new());
    let (gated, _) = get(&app, "/api/identity", None).await;
    assert_eq!(
        gated,
        StatusCode::UNAUTHORIZED,
        "the daemon asks for a login"
    );

    let (status, body) = get(&app, "/api/neighbor", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let reply: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&body).unwrap();
    let keys: BTreeSet<&str> = reply.keys().map(String::as_str).collect();
    assert_eq!(keys, BTreeSet::from(["avatar", "name", "port"]));
    assert_eq!(reply["name"], "alpha");
    assert_eq!(reply["avatar"], "🦊");
    assert_eq!(reply["port"], auth.bound_port());
    golden::check("api-neighbor", serde_json::Value::Object(reply), &["/port"]);
}

#[tokio::test]
async fn a_hidden_daemon_answers_404_on_the_neighbor_route() {
    let store = tempfile::tempdir().unwrap();
    neighbors::set_hidden_in(store.path(), true).unwrap();
    let (app, _) = daemon("alpha", A_ID, store.path(), Vec::new());
    let (status, _) = get(&app, "/api/neighbor", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn two_daemons_list_each_other() {
    let (a_store, b_store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b_port) = a_and_b(a_store.path(), b_store.path()).await;
    let (status, body) = get(&a, "/api/neighbors", None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(listed(&body), [("bravo".to_owned(), b_port)]);
    let reply: serde_json::Value = serde_json::from_str(&body).unwrap();
    golden::check("api-neighbors", reply, &["/neighbors/0/port"]);
}

#[tokio::test]
async fn a_hidden_neighbor_is_not_listed() {
    let (a_store, b_store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    neighbors::set_hidden_in(b_store.path(), true).unwrap();
    let (a, _) = a_and_b(a_store.path(), b_store.path()).await;
    let (_, body) = get(&a, "/api/neighbors", None).await;
    assert!(listed(&body).is_empty(), "{body}");
}

#[tokio::test]
async fn a_forwarded_request_gets_no_neighbors() {
    let (a_store, b_store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b_port) = a_and_b(a_store.path(), b_store.path()).await;
    for header in [
        ("x-forwarded-host", "desk.example.net"),
        ("forwarded", "host=desk.example.net;proto=https"),
        ("x-forwarded-proto", "https"),
        ("x-real-ip", "203.0.113.7"),
        ("x-forwarded-for", "203.0.113.8"),
    ] {
        let (status, body) = get(&a, "/api/neighbors", Some(header)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(listed(&body).is_empty(), "{header:?}: {body}");
    }
    let (_, body) = get(&a, "/api/neighbors", None).await;
    assert_eq!(listed(&body), [("bravo".to_owned(), b_port)], "B answers");
}
