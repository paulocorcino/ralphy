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
        operations: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        engines: ralphy_containers::EngineSearch::default(),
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

/// A store in `dir` whose registry holds `owner/target`, and an in-memory provider that holds
/// one version of a vault sent by `Host-A`.
fn restore_scene(dir: &std::path::Path) -> (Arc<dyn CloudStorage>, String) {
    use ralphy_cloud_storage::InMemory;
    let source = dir.join("source");
    let target = dir.join("target");
    std::fs::create_dir_all(&source).expect("a source folder");
    std::fs::create_dir_all(&target).expect("a target folder");
    let pw = "route-test-password-1234";
    let password = serde_json::json!({ "password": pw, "confirm": pw });
    let made = crate::vault::run(crate::vault::VaultVerb::Create, &source, dir, &password);
    assert_eq!(made["status"], "ok", "{made}");
    std::fs::write(source.join(".env"), b"KEY=value\n").expect("a file");
    let add = serde_json::json!({ "path": ".env" });
    let added = crate::vault::run(crate::vault::VaultVerb::Add, &source, dir, &add);
    assert_eq!(added["status"], "ok", "{added}");
    let mut repos = crate::registry::RegistryStore::default();
    repos.upsert("owner/target", &target.to_string_lossy());
    crate::registry::save_to(&repos, &dir.join("repos.toml")).expect("a registry");

    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    let space = Space::new("vaults").expect("the vaults space");
    let copy = "0b0e8f5e-6c3b-4f6a-9d7e-1a2b3c4d5e6f";
    let label = serde_json::json!({
        "version": 1,
        "label": {"folder": "source", "remote": null},
        "origin_host": "Host-A",
        "created": "2026-12-13T10:00:00Z",
    });
    let meta_key = Key::new(&format!("{copy}/meta.json")).expect("a key");
    let label = serde_json::to_vec(&label).expect("JSON");
    storage
        .create(&space, &meta_key, &label, &Meta::default())
        .expect("a meta.json");
    let name = "20261213T100000Z-host-a-0000abcd.vault";
    let key = Key::new(&format!("{copy}/versions/{name}")).expect("a key");
    let pairs = [("host", "host-a"), ("parent", "")]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .into();
    let bytes = std::fs::read(source.join(".ralphy.vault")).expect("the vault");
    storage
        .create(&space, &key, &bytes, &Meta::new(pairs).expect("a meta"))
        .expect("a version");
    (Arc::new(storage), copy.to_owned())
}

#[tokio::test]
async fn the_list_and_an_install_reply_their_shapes() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (storage, copy) = restore_scene(dir.path());
    let app = router_over(dir.path(), Some(storage), auth::AuthState::localhost());
    let copies = json(&app, request("GET", "/api/cloud-storage/copies", "")).await;
    assert_eq!(copies["copies"][0]["copy"], copy.as_str(), "{copies}");
    golden::check(
        "api-cloud-storage-copies",
        copies,
        &["/copies/0/versions/0/created", "/copies/0/versions/0/size"],
    );
    let body = serde_json::json!({
        "copy": copy,
        "version": "20261213T100000Z-host-a-0000abcd.vault",
        "repo": "owner/target",
    });
    let installed = json(
        &app,
        request("POST", "/api/cloud-storage/install", &body.to_string()),
    )
    .await;
    assert_eq!(installed["backup"], serde_json::Value::Null, "{installed}");
    let path = installed["installed"].as_str().expect("a path");
    assert!(std::path::Path::new(path).is_file(), "{installed}");
    golden::check("api-cloud-storage-install", installed, &["/installed"]);
}

#[tokio::test]
async fn a_bearer_cannot_install_a_cloud_copy() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (storage, copy) = restore_scene(dir.path());
    let app = router_over(dir.path(), Some(storage), auth::AuthState::localhost());
    let body = serde_json::json!({
        "copy": copy,
        "version": "20261213T100000Z-host-a-0000abcd.vault",
        "repo": "owner/target",
    });
    for (method, uri, body) in [
        ("GET", "/api/cloud-storage/copies", String::new()),
        ("POST", "/api/cloud-storage/install", body.to_string()),
    ] {
        let mut req = request(method, uri, &body);
        req.headers_mut().insert(
            header::AUTHORIZATION,
            header::HeaderValue::from_static("Bearer the-daemon-token"),
        );
        let response = app.clone().oneshot(req).await.expect("the router answers");
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(!dir.path().join("target/.ralphy.vault").exists());
}

const VERSION: &str = "20261213T100000Z-host-a-0000abcd.vault";

/// A request from a browser on this computer.
fn local(uri: &str, body: &serde_json::Value) -> Request<Body> {
    let mut req = request("POST", uri, &body.to_string());
    req.headers_mut().insert(
        header::HOST,
        header::HeaderValue::from_static("127.0.0.1:7257"),
    );
    req
}

#[tokio::test]
async fn open_restore_entry_and_delete_reply_their_shapes() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (storage, copy) = restore_scene(dir.path());
    let app = router_over(dir.path(), Some(storage), auth::AuthState::localhost());
    let open = serde_json::json!({
        "copy": copy, "version": VERSION, "password": "route-test-password-1234",
    });
    let opened = json(&app, local("/api/cloud-storage/open", &open)).await;
    assert_eq!(opened["entries"][0]["path"], ".env", "{opened}");
    golden::check("api-cloud-storage-open", opened, &["/entries/0/last"]);
    let entry = serde_json::json!({
        "copy": copy, "version": VERSION, "entry": ".env", "repo": "owner/target",
    });
    let restored = json(&app, local("/api/cloud-storage/restore-entry", &entry)).await;
    assert_eq!(restored["restored"], true, "{restored}");
    let written = std::fs::read(dir.path().join("target/.env")).expect("the restored file");
    assert_eq!(written, b"KEY=value\n");
    golden::check("api-cloud-storage-restore-entry", restored, &[]);
    let gone = serde_json::json!({ "copy": copy });
    let deleted = json(&app, local("/api/cloud-storage/delete", &gone)).await;
    assert_eq!(deleted, serde_json::json!({"deleted": 2}));
    golden::check("api-cloud-storage-delete", deleted, &[]);
}

#[tokio::test]
async fn a_bearer_cannot_open_or_delete_a_cloud_copy() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (storage, copy) = restore_scene(dir.path());
    let app = router_over(
        dir.path(),
        Some(Arc::clone(&storage)),
        auth::AuthState::localhost(),
    );
    let bodies = [
        (
            "/api/cloud-storage/open",
            serde_json::json!({
                "copy": copy, "version": VERSION, "password": "route-test-password-1234",
            }),
        ),
        (
            "/api/cloud-storage/restore-entry",
            serde_json::json!({
                "copy": copy, "version": VERSION, "entry": ".env", "repo": "owner/target",
            }),
        ),
        (
            "/api/cloud-storage/delete",
            serde_json::json!({ "copy": copy }),
        ),
    ];
    for (uri, body) in bodies {
        let mut req = local(uri, &body);
        req.headers_mut().insert(
            header::AUTHORIZATION,
            header::HeaderValue::from_static("Bearer the-daemon-token"),
        );
        let response = app.clone().oneshot(req).await.expect("the router answers");
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{uri}");
    }
    let space = Space::new("vaults").expect("the vaults space");
    let left = storage.list(&space, &format!("{copy}/")).expect("a list");
    assert_eq!(left.len(), 2, "the copy is still there");
    assert!(!dir.path().join("target/.env").exists());
}

#[tokio::test]
async fn a_secret_on_a_request_in_clear_text_is_426() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (storage, copy) = restore_scene(dir.path());
    let app = router_over(dir.path(), Some(storage), auth::AuthState::localhost());
    let bodies = [
        (
            "/api/cloud-storage/open",
            serde_json::json!({
                "copy": copy, "version": VERSION, "password": "route-test-password-1234",
            }),
        ),
        (
            "/api/cloud-storage/restore-entry",
            serde_json::json!({
                "copy": copy, "version": VERSION, "entry": ".env", "repo": "owner/target",
            }),
        ),
    ];
    for (uri, body) in bodies {
        let mut req = local(uri, &body);
        req.headers_mut().insert(
            "x-forwarded-for",
            header::HeaderValue::from_static("192.0.2.7"),
        );
        let response = app.clone().oneshot(req).await.expect("the router answers");
        assert_eq!(response.status(), StatusCode::UPGRADE_REQUIRED, "{uri}");
    }
    assert!(!dir.path().join("target/.env").exists());
}
