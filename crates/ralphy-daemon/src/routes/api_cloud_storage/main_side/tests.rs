//! The routes a main daemon calls on its peer: only a daemon's bearer reaches them, the bytes
//! need the peer's switch, and a result names the vault it is for.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use tower::ServiceExt;

use crate::routes::{router_ticking_every, store_identity, RouterDependencies};
use crate::tests::golden;
use crate::{attention, auth, epoch, identity, mux, session, totp, StorePaths};

const PASSWORD: &str = "main-side-route-password";
pub(super) const REPO: &str = "owner/project";
pub(super) const DAEMON: (header::HeaderName, &str) =
    (header::AUTHORIZATION, "Bearer the-daemon-token");
/// The id of the main daemon that claims the peer in these tests.
pub(super) const MAIN_A: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAA";

fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// A peer router over a store in `dir`, with no storage provider.
pub(super) fn peer_router(dir: &Path, auth: Arc<auth::AuthState>) -> axum::Router {
    peer_router_with(dir, auth, None)
}

/// A peer router over a store in `dir`, with the storage provider `storage`.
pub(super) fn peer_router_with(
    dir: &Path,
    auth: Arc<auth::AuthState>,
    storage: Option<Arc<dyn ralphy_cloud_storage::CloudStorage>>,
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
    let me = identity::Identity {
        id: ulid::Ulid::nil(),
        name: "Peer-Host".into(),
        avatar: "🐺".into(),
    };
    router_ticking_every(
        store_identity(Some(me), &registry),
        registry,
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), attention::tick::EVERY),
        (shutdown(), dependencies),
    )
}

/// The store `dir` registers `REPO` at `dir/project`, which holds a new vault.
pub(super) fn registered_vault(dir: &Path) -> PathBuf {
    let project = dir.join("project");
    std::fs::create_dir_all(&project).expect("a project folder");
    let payload = serde_json::json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = crate::vault::run(crate::vault::VaultVerb::Create, &project, dir, &payload);
    assert_eq!(made["status"], "ok", "{made}");
    let mut repos = crate::registry::RegistryStore::default();
    repos.upsert(REPO, &project.to_string_lossy());
    crate::registry::save_to(&repos, &dir.join("repos.toml")).expect("a registry");
    project
}

pub(super) fn request(
    method: &str,
    uri: &str,
    body: &str,
    headers: &[(header::HeaderName, &str)],
) -> Request<Body> {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        req = req.header(name, *value);
    }
    req.body(Body::from(body.to_owned())).expect("a request")
}

pub(super) async fn answer(
    app: &axum::Router,
    req: Request<Body>,
) -> (StatusCode, serde_json::Value) {
    let response = app.clone().oneshot(req).await.expect("the router answers");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 24)
        .await
        .expect("the body");
    let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

/// The bytes route of the vault of `REPO`, asked by the main daemon `main`.
pub(super) fn vault_uri_for(main: &str) -> String {
    format!(
        "/api/cloud-storage/main/vault?repo={}&main={main}",
        REPO.replace('/', "%2F")
    )
}

fn vault_uri() -> String {
    vault_uri_for(MAIN_A)
}

/// The main daemon `main` claims the peer `app`; the answer of the claim route.
pub(super) async fn claim(app: &axum::Router, main: &str) -> (StatusCode, serde_json::Value) {
    let body = serde_json::json!({ "daemon_id": main }).to_string();
    let uri = "/api/cloud-storage/main";
    answer(app, request("POST", uri, &body, &[DAEMON])).await
}

/// The vault id of the vault of `project`, as `vault.state` shows it.
pub(super) fn vault_id(store: &Path, project: &Path) -> String {
    let verb = crate::vault::VaultVerb::State;
    let none = serde_json::json!({});
    let state = crate::vault::run_with_cloud(verb, project, store, &none, None);
    let id = state["cloud"]["vault_id"].as_str().expect("a vault id");
    id.to_owned()
}

pub(super) fn result_body(vault_id: &str, outcome: &str) -> serde_json::Value {
    serde_json::json!({
        "main": MAIN_A,
        "repo": REPO,
        "vault_id": vault_id,
        "hash": "a".repeat(64),
        "outcome": outcome,
        "version": "20261214T080000Z-peer-host-0000abcd.vault",
        "at": "2026-12-14T08:00:00Z",
    })
}

#[tokio::test]
async fn the_vault_bytes_are_refused_while_the_switch_is_off() {
    let dir = tempfile::tempdir().expect("a temp dir");
    registered_vault(dir.path());
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    assert_eq!(claim(&app, MAIN_A).await.0, StatusCode::OK);
    let (status, body) = answer(&app, request("GET", &vault_uri(), "", &[DAEMON])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::Value::Null, "no bytes: {body}");
}

#[tokio::test]
async fn the_bytes_of_an_excluded_vault_are_refused() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let project = registered_vault(dir.path());
    crate::vault::set_vault_space(dir.path(), true).expect("the switch is on");
    let exclude = serde_json::json!({ "excluded": true });
    let verb = crate::vault::VaultVerb::CloudExclude;
    let done = crate::vault::run(verb, &project, dir.path(), &exclude);
    assert_eq!(done["status"], "ok", "{done}");
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    assert_eq!(claim(&app, MAIN_A).await.0, StatusCode::OK);
    let (status, body) = answer(&app, request("GET", &vault_uri(), "", &[DAEMON])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::Value::Null, "no bytes: {body}");
}

#[tokio::test]
async fn a_result_for_another_vault_id_records_nothing() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let project = registered_vault(dir.path());
    crate::vault::set_vault_space(dir.path(), true).expect("the switch is on");
    let state_file = dir.path().join("cloud-vaults.json");
    let before = std::fs::read(&state_file).expect("the state file");
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    assert_eq!(claim(&app, MAIN_A).await.0, StatusCode::OK);
    let other = "0b0e8f5e-6c3b-4f6a-9d7e-1a2b3c4d5e6f";
    assert_ne!(other, vault_id(dir.path(), &project));
    let body = result_body(other, "sent").to_string();
    let uri = "/api/cloud-storage/main/result";
    let (status, _) = answer(&app, request("POST", uri, &body, &[DAEMON])).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(std::fs::read(&state_file).expect("the state file"), before);
}

pub(super) fn session_policy() -> (auth::AuthPolicy, epoch::SessionEpoch) {
    let session_epoch = epoch::SessionEpoch::in_memory_detached();
    let policy = auth::AuthPolicy::Session(Arc::new(auth::SessionAuth {
        token: "tok".to_owned(),
        totp: totp::Seed::from_bytes(b"12345678901234567890".to_vec()),
        password: None,
        epoch: session_epoch.clone(),
        revoked: auth::RevokedLogins::default(),
    }));
    (policy, session_epoch)
}

/// The session cookie of a login on `app`.
pub(super) async fn page_cookie(app: &axum::Router) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a clock after 1970")
        .as_secs();
    let seed = totp::Seed::from_bytes(b"12345678901234567890".to_vec());
    let login = Request::builder()
        .method("POST")
        .uri("/api/login")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(format!("code={}", seed.code_at(now / 30))))
        .expect("a request");
    let response = app
        .clone()
        .oneshot(login)
        .await
        .expect("the router answers");
    assert_eq!(response.status(), StatusCode::OK);
    response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .expect("a session cookie")
        .to_owned()
}

#[tokio::test]
async fn a_page_session_cannot_call_the_routes_for_a_main_daemon() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let project = registered_vault(dir.path());
    crate::vault::set_vault_space(dir.path(), true).expect("the switch is on");
    let (policy, session_epoch) = session_policy();
    let app = peer_router(dir.path(), auth::AuthState::fixed(policy, session_epoch));
    let cookie = page_cookie(&app).await;
    let result = result_body(&vault_id(dir.path(), &project), "sent").to_string();
    for (method, uri, body) in [
        (
            "GET",
            "/api/cloud-storage/main/vaults".to_owned(),
            String::new(),
        ),
        ("GET", vault_uri(), String::new()),
        ("POST", "/api/cloud-storage/main/result".to_owned(), result),
    ] {
        let page = request(method, &uri, &body, &[(header::COOKIE, &cookie)]);
        let (status, _) = answer(&app, page).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let daemon = request("GET", "/api/cloud-storage/main/vaults", "", &[DAEMON_TOK]);
    assert_eq!(
        answer(&app, daemon).await.0,
        StatusCode::OK,
        "a daemon's bearer"
    );
}

const DAEMON_TOK: (header::HeaderName, &str) = (header::AUTHORIZATION, "Bearer tok");

#[tokio::test]
async fn the_routes_for_a_main_daemon_reply_their_shapes() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let project = registered_vault(dir.path());
    crate::vault::set_vault_space(dir.path(), true).expect("the switch is on");
    let app = peer_router(dir.path(), auth::AuthState::localhost());
    let (status, claimed) = claim(&app, MAIN_A).await;
    assert_eq!(status, StatusCode::OK, "{claimed}");
    golden::check("api-cloud-storage-main", claimed, &[]);
    let id = vault_id(dir.path(), &project);
    let body = result_body(&id, "sent").to_string();
    let uri = "/api/cloud-storage/main/result";
    let (status, recorded) = answer(&app, request("POST", uri, &body, &[DAEMON])).await;
    assert_eq!(status, StatusCode::OK, "{recorded}");
    golden::check("api-cloud-storage-main-result", recorded, &[]);

    let uri = "/api/cloud-storage/main/vaults";
    let (status, list) = answer(&app, request("GET", uri, "", &[DAEMON])).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["vaults"][0]["vault_id"], id.as_str(), "{list}");
    let volatile = ["/vaults/0/vault_id", "/vaults/0/size", "/vaults/0/hash"];
    golden::check("api-cloud-storage-main-vaults", list, &volatile);

    let (status, given) = answer(&app, request("GET", &vault_uri(), "", &[DAEMON])).await;
    assert_eq!(status, StatusCode::OK, "{given}");
    let encoded = given["bytes"].as_str().expect("base64 bytes");
    let bytes = data_encoding::BASE64
        .decode(encoded.as_bytes())
        .expect("base64");
    let file = std::fs::read(project.join(".ralphy.vault")).expect("the vault file");
    assert_eq!(bytes, file);
    golden::check(
        "api-cloud-storage-main-vault",
        given,
        &["/vault_id", "/hash", "/bytes"],
    );
}
