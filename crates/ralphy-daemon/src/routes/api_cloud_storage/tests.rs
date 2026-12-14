//! The cloud storage routes over a small test port that gives a code on
//! connect and the account once a code was given.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use ralphy_cloud_storage::{CloudStorage, Connection, Key, Meta, Object, Space, StorageError};
use tower::ServiceExt;

use super::status_every;
use crate::routes::{router_ticking_every, store_identity, RouterDependencies};
use crate::tests::golden;
use crate::{attention, auth, epoch, mux, router, session, totp, StorePaths};

/// Waiting after `connect`, connected on the next `status`; counts `status`.
#[derive(Debug, Default)]
struct TestPort {
    code_given: AtomicBool,
    status_calls: AtomicUsize,
}

impl CloudStorage for TestPort {
    fn connect(&self) -> Result<Connection, StorageError> {
        self.code_given.store(true, Ordering::SeqCst);
        Ok(Connection::Waiting {
            user_code: "ABCD-EFGH".to_owned(),
            verify_url: "https://example.test/device".to_owned(),
            expires_at: "2026-12-14T12:00:00Z".parse().expect("a fixed time"),
        })
    }
    fn disconnect(&self) -> Result<(), StorageError> {
        self.code_given.store(false, Ordering::SeqCst);
        Ok(())
    }
    fn status(&self) -> Result<Connection, StorageError> {
        self.status_calls.fetch_add(1, Ordering::SeqCst);
        if self.code_given.load(Ordering::SeqCst) {
            return Ok(Connection::Connected {
                account: "operator@example.test".to_owned(),
            });
        }
        Ok(Connection::Disconnected)
    }
    fn create(&self, _: &Space, _: &Key, _: &[u8], _: &Meta) -> Result<Object, StorageError> {
        Err(StorageError::NotConnected)
    }
    fn list(&self, _: &Space, _: &str) -> Result<Vec<Object>, StorageError> {
        Err(StorageError::NotConnected)
    }
    fn get(&self, _: &Space, _: &Key) -> Result<Vec<u8>, StorageError> {
        Err(StorageError::NotConnected)
    }
    fn stat(&self, _: &Space, _: &Key) -> Result<Option<Object>, StorageError> {
        Err(StorageError::NotConnected)
    }
    fn delete(&self, _: &Space, _: &Key) -> Result<(), StorageError> {
        Err(StorageError::NotConnected)
    }
}

fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// A router over a store in `dir` whose cloud storage is `storage`.
fn router_over(
    dir: &std::path::Path,
    storage: Option<Arc<dyn CloudStorage>>,
    auth: Arc<auth::AuthState>,
) -> axum::Router {
    let registry = dir.join("repos.toml");
    let dependencies = RouterDependencies {
        auth,
        roster_locator: Arc::new(session::Agent::locate_program),
        page_sockets: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        cloud_storage: storage,
    };
    router_ticking_every(
        store_identity(None, &registry),
        registry,
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), attention::tick::EVERY),
        (shutdown(), dependencies),
    )
}

fn request(method: &str, uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("a request")
}

async fn json(app: &axum::Router, req: Request<Body>) -> serde_json::Value {
    let response = app.clone().oneshot(req).await.expect("the router answers");
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .expect("the body");
    serde_json::from_slice(&body).expect("JSON")
}

#[tokio::test]
async fn without_a_provider_cloud_storage_says_so() {
    let app = router(
        None,
        PathBuf::from("does-not-exist"),
        PathBuf::from("does-not-exist"),
        StorePaths::default(),
        Instant::now(),
        shutdown(),
        auth::AuthState::localhost(),
    );
    let state = json(&app, request("GET", "/api/cloud-storage?local=1", "")).await;
    assert_eq!(
        state,
        serde_json::json!({
            "provider": null,
            "connection": {"state": "disconnected"},
            "vault_space": false,
        })
    );
}

#[tokio::test]
async fn connect_then_state_gives_the_account() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app = router_over(
        dir.path(),
        Some(Arc::new(TestPort::default())),
        auth::AuthState::localhost(),
    );
    let waiting = json(&app, request("POST", "/api/cloud-storage/connect", "{}")).await;
    assert_eq!(
        waiting,
        serde_json::json!({
            "state": "waiting",
            "user_code": "ABCD-EFGH",
            "verify_url": "https://example.test/device",
            "expires_at": "2026-12-14T12:00:00Z",
        })
    );
    golden::check("api-cloud-storage-connect", waiting, &[]);
    let state = json(&app, request("GET", "/api/cloud-storage", "")).await;
    assert_eq!(
        state,
        serde_json::json!({
            "local": {
                "provider": "google-drive",
                "connection": {"state": "connected", "account": "operator@example.test"},
                "vault_space": false,
            },
            "peers": [],
        })
    );
    golden::check("api-cloud-storage", state, &[]);
    let gone = json(&app, request("POST", "/api/cloud-storage/disconnect", "{}")).await;
    assert_eq!(gone, serde_json::json!({"state": "disconnected"}));
    golden::check("api-cloud-storage-disconnect", gone, &[]);
}

#[tokio::test]
async fn cloud_storage_routes_need_a_login() {
    let session_epoch = epoch::SessionEpoch::in_memory_detached();
    let policy = auth::AuthPolicy::Session(Arc::new(auth::SessionAuth {
        token: "tok".to_owned(),
        totp: totp::Seed::from_bytes(b"12345678901234567890".to_vec()),
        password: None,
        epoch: session_epoch.clone(),
        revoked: auth::RevokedLogins::default(),
    }));
    let dir = tempfile::tempdir().expect("a temp dir");
    let app = router_over(
        dir.path(),
        Some(Arc::new(TestPort::default())),
        auth::AuthState::fixed(policy, session_epoch),
    );
    for (method, uri) in [
        ("GET", "/api/cloud-storage"),
        ("POST", "/api/cloud-storage/connect"),
        ("POST", "/api/cloud-storage/disconnect"),
        ("POST", "/api/cloud-storage/space"),
    ] {
        let response = app
            .clone()
            .oneshot(request(method, uri, "{}"))
            .await
            .expect("the router answers");
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {uri}"
        );
    }
}

#[tokio::test]
async fn the_space_switch_takes_only_a_bool() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app = router_over(
        dir.path(),
        Some(Arc::new(TestPort::default())),
        auth::AuthState::localhost(),
    );
    for body in [
        r#"{"vaults": "yes"}"#,
        "{}",
        r#"{"vaults": true, "more": 1}"#,
    ] {
        let response = app
            .clone()
            .oneshot(request("POST", "/api/cloud-storage/space", body))
            .await
            .expect("the router answers");
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{body}");
    }
    let state = json(&app, request("GET", "/api/cloud-storage?local=1", "")).await;
    assert_eq!(state["vault_space"], false);
    assert!(!dir.path().join("cloud-vaults.json").exists());

    let on = r#"{"vaults": true}"#;
    let set = json(&app, request("POST", "/api/cloud-storage/space", on)).await;
    assert_eq!(set, serde_json::json!({"vault_space": true}));
    golden::check("api-cloud-storage-space", set, &[]);
    let state = json(&app, request("GET", "/api/cloud-storage?local=1", "")).await;
    assert_eq!(state["vault_space"], true);
}

#[tokio::test]
async fn the_daily_task_keeps_the_token_fresh() {
    let port = Arc::new(TestPort::default());
    let (stop, rx) = tokio::sync::watch::channel(false);
    let storage: Arc<dyn CloudStorage> = Arc::<TestPort>::clone(&port);
    let task = tokio::spawn(status_every(storage, Duration::from_millis(50), rx));
    let deadline = Instant::now() + Duration::from_secs(10);
    while port.status_calls.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stop.send(true).expect("the task listens");
    task.await.expect("the task ends");
    assert!(
        port.status_calls.load(Ordering::SeqCst) >= 2,
        "status was not called"
    );
}
