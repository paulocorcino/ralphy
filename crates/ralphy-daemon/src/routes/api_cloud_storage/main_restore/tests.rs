//! The writes a main daemon relays to its peer: a vault there is replaced only with a grant
//! of its checkout, a lost vault needs none, and an entry always needs one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use tower::ServiceExt;

use crate::routes::{router_ticking_every, store_identity, RouterDependencies};
use crate::tests::golden;
use crate::vault::{self, VaultVerb};
use crate::{attention, auth, identity, mux, session, StorePaths};

const PASSWORD: &str = "main-restore-route-password";
const REPO: &str = "owner/project";
const OTHER_REPO: &str = "owner/other";
const VERSION: &str = "20261214T080000Z-host-a-0000abcd.vault";
const DAEMON: (&str, &str) = ("authorization", "Bearer the-daemon-token");
const LOOPBACK: (&str, &str) = ("host", "127.0.0.1:7257");
const GRANT: &str = "x-ralphy-vault-grant";
const INSTALL: &str = "/api/cloud-storage/main/install";
const ENTRY: &str = "/api/cloud-storage/main/restore-entry";

fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// A peer router over a store in `dir`, with no storage provider.
fn peer_router(dir: &Path) -> axum::Router {
    let registry = dir.join("repos.toml");
    let dependencies = RouterDependencies {
        auth: auth::AuthState::localhost(),
        roster_locator: Arc::new(session::Agent::locate_program),
        page_sockets: mux::Sockets::default(),
        operations: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        engines: ralphy_containers::EngineSearch::default(),
        cloud_storage: None,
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

/// Registers each `(slug, folder)` in the store `dir`; the folders are made.
fn register(dir: &Path, projects: &[(&str, &str)]) -> Vec<PathBuf> {
    let mut repos = crate::registry::RegistryStore::default();
    let mut roots = Vec::new();
    for (slug, folder) in projects {
        let root = dir.join(folder);
        std::fs::create_dir_all(&root).expect("a project folder");
        repos.upsert(slug, &root.to_string_lossy());
        roots.push(root);
    }
    crate::registry::save_to(&repos, &dir.join("repos.toml")).expect("a registry");
    roots
}

/// A new vault in `checkout`, open in the store `store`.
fn make_vault(checkout: &Path, store: &Path) {
    let payload = serde_json::json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = vault::run(VaultVerb::Create, checkout, store, &payload);
    assert_eq!(made["status"], "ok", "{made}");
}

/// The bytes of a vault made apart from every store of the test.
fn other_vault() -> Vec<u8> {
    let apart = tempfile::tempdir().expect("a temp dir");
    let checkout = apart.path().join("source");
    std::fs::create_dir_all(&checkout).expect("a folder");
    make_vault(&checkout, apart.path());
    std::fs::read(checkout.join(vault::FILE_NAME)).expect("the vault")
}

fn install_body(bytes: &[u8]) -> String {
    serde_json::json!({
        "repo": REPO,
        "version": VERSION,
        "created": "2026-12-14T08:00:00Z",
        "bytes": data_encoding::BASE64.encode(bytes),
    })
    .to_string()
}

fn entry_body() -> String {
    serde_json::json!({
        "repo": REPO,
        "entry": "config/.env",
        "content": data_encoding::BASE64.encode(b"KEY=restored\n"),
        "overwrite": false,
    })
    .to_string()
}

fn post(uri: &str, body: String, headers: &[(&str, &str)]) -> Request<Body> {
    let mut req = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    req.body(Body::from(body)).expect("a request")
}

async fn answer(app: &axum::Router, req: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = app.clone().oneshot(req).await.expect("the router answers");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("the body");
    let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

/// The backups an install kept beside the vault of `checkout`.
fn backups(checkout: &Path) -> Vec<PathBuf> {
    let prefix = format!("{}.bak-", vault::FILE_NAME);
    std::fs::read_dir(checkout)
        .expect("the checkout")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            name.is_some_and(|n| n.starts_with(&prefix))
        })
        .collect()
}

/// A store with `REPO`, whose checkout holds an open vault, and a grant of that checkout.
fn granted_vault(dir: &Path) -> (PathBuf, String) {
    let project = register(dir, &[(REPO, "project")]).remove(0);
    make_vault(&project, dir);
    let grant = vault::make_grant(dir, &project).expect("a grant");
    (project, grant)
}

#[tokio::test]
async fn an_install_on_the_peer_keeps_the_dated_backup() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (project, grant) = granted_vault(dir.path());
    let old = std::fs::read(project.join(vault::FILE_NAME)).expect("the vault");
    let new = other_vault();
    let app = peer_router(dir.path());
    let req = post(INSTALL, install_body(&new), &[DAEMON, (GRANT, &grant)]);
    let (status, installed) = answer(&app, req).await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let written = std::fs::read(project.join(vault::FILE_NAME)).expect("the vault");
    assert_eq!(written, new);
    let kept = backups(&project);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(&kept[0]).expect("the backup"), old);
    let backup = installed["backup"].as_str().expect("a backup path");
    assert_eq!(Path::new(backup), kept[0]);
    golden::check(
        "api-cloud-storage-main-install",
        installed,
        &["/installed", "/backup"],
    );
}

#[tokio::test]
async fn an_install_on_the_peer_records_the_parent() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (_, grant) = granted_vault(dir.path());
    let app = peer_router(dir.path());
    let req = post(
        INSTALL,
        install_body(&other_vault()),
        &[DAEMON, (GRANT, &grant)],
    );
    assert_eq!(answer(&app, req).await.0, StatusCode::OK);
    let list = Request::builder()
        .uri("/api/cloud-storage/main/vaults")
        .header(DAEMON.0, DAEMON.1)
        .body(Body::empty())
        .expect("a request");
    let (status, list) = answer(&app, list).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["vaults"][0]["last_version"], VERSION, "{list}");
}

#[tokio::test]
async fn a_token_without_a_grant_cannot_replace_a_peer_vault() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let roots = register(dir.path(), &[(REPO, "project"), (OTHER_REPO, "other")]);
    for root in &roots {
        make_vault(root, dir.path());
    }
    let other_grant = vault::make_grant(dir.path(), &roots[1]).expect("a grant");
    let before = std::fs::read(roots[0].join(vault::FILE_NAME)).expect("the vault");
    let app = peer_router(dir.path());
    let body = install_body(&other_vault());
    for headers in [vec![DAEMON], vec![DAEMON, (GRANT, other_grant.as_str())]] {
        let (status, _) = answer(&app, post(INSTALL, body.clone(), &headers)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}");
    }
    let after = std::fs::read(roots[0].join(vault::FILE_NAME)).expect("the vault");
    assert_eq!(after, before);
    assert_eq!(backups(&roots[0]), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn a_token_installs_into_a_peer_checkout_with_no_vault() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let project = register(dir.path(), &[(REPO, "project")]).remove(0);
    let new = other_vault();
    let app = peer_router(dir.path());
    let (status, installed) = answer(&app, post(INSTALL, install_body(&new), &[DAEMON])).await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    assert_eq!(installed["backup"], serde_json::Value::Null, "{installed}");
    let written = std::fs::read(project.join(vault::FILE_NAME)).expect("the vault");
    assert_eq!(written, new);
    assert_eq!(backups(&project), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn a_restored_entry_needs_a_grant_of_the_checkout() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (project, grant) = granted_vault(dir.path());
    let target = project.join("config/.env");
    let app = peer_router(dir.path());
    let (status, _) = answer(&app, post(ENTRY, entry_body(), &[DAEMON, LOOPBACK])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!target.exists(), "no grant writes no file");
    let granted = [DAEMON, LOOPBACK, (GRANT, grant.as_str())];
    let (status, restored) = answer(&app, post(ENTRY, entry_body(), &granted)).await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["restored"], true, "{restored}");
    assert_eq!(
        std::fs::read(&target).expect("the entry"),
        b"KEY=restored\n"
    );
    golden::check("api-cloud-storage-main-restore-entry", restored, &[]);
}

#[tokio::test]
async fn a_granted_entry_on_a_request_in_clear_text_is_426() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (project, grant) = granted_vault(dir.path());
    let app = peer_router(dir.path());
    let forwarded = ("x-forwarded-for", "192.0.2.7");
    let headers = [DAEMON, LOOPBACK, forwarded, (GRANT, grant.as_str())];
    let (status, _) = answer(&app, post(ENTRY, entry_body(), &headers)).await;
    assert_eq!(status, StatusCode::UPGRADE_REQUIRED);
    assert!(!project.join("config/.env").exists(), "nothing is written");
}

#[tokio::test]
async fn an_install_of_bytes_that_are_not_a_vault_is_refused() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let (project, grant) = granted_vault(dir.path());
    let before = std::fs::read(project.join(vault::FILE_NAME)).expect("the vault");
    let app = peer_router(dir.path());
    let body = install_body(b"these bytes are not a vault");
    let (status, _) = answer(&app, post(INSTALL, body, &[DAEMON, (GRANT, &grant)])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let after = std::fs::read(project.join(vault::FILE_NAME)).expect("the vault");
    assert_eq!(after, before);
    assert_eq!(backups(&project), Vec::<PathBuf>::new());
}
