//! A restore into a peer checkout through the main daemon: two daemons on loopback, the peer
//! with no storage provider, the main with an in-memory one that holds a copy.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use ralphy_cloud_storage::{CloudStorage, InMemory, Key, Meta, Space};
use tower::ServiceExt;

use crate::routes::{router_ticking_every, store_identity, RouterDependencies};
use crate::tests::golden;
use crate::vault::{self, Kept, PeerCheckout, VaultVerb};
use crate::{attention, auth, identity, mux, peer, session, StorePaths};

const PASSWORD: &str = "restore-peer-route-password";
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const MAIN_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAA";
const OWN_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAB";
const REPO: &str = "owner/project";
const COPY: &str = "0b0e8f5e-6c3b-4f6a-9d7e-1a2b3c4d5e6f";
const VERSION: &str = "20261213T100000Z-host-a-0000abcd.vault";
const LOOPBACK: (&str, &str) = ("host", "127.0.0.1:7257");

fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// A daemon router over a store in `dir`, named `name` with the id `id`.
fn daemon(
    dir: &Path,
    (id, name): (&str, &str),
    storage: Option<Arc<dyn CloudStorage>>,
) -> axum::Router {
    let registry = dir.join("repos.toml");
    let dependencies = RouterDependencies {
        auth: auth::AuthState::localhost(),
        roster_locator: Arc::new(session::Agent::locate_program),
        page_sockets: mux::Sockets::default(),
        operations: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        engines: ralphy_containers::EngineSearch::default(),
        cloud_storage: storage,
    };
    let me = identity::Identity {
        id: ulid::Ulid::from_string(id).expect("a daemon id"),
        name: name.into(),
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

async fn serve(app: axum::Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let port = listener.local_addr().expect("the bound address").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

/// Writes the descriptor of the peer `id` on loopback `port` into the store `store`.
fn announce(store: &Path, id: &str, port: u16) {
    let descriptor = peer::PeerDescriptor {
        daemon_id: id.into(),
        name: "other".into(),
        avatar: "🐺".into(),
        address: "127.0.0.1".into(),
        port,
        environment: "WSL: Ubuntu".into(),
        os: String::new(),
        token: "tok".into(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    };
    peer::write_descriptor(store, &descriptor).expect("the peer descriptor");
}

/// Registers `slug` at `dir/<folder>` in the store `dir`.
fn register(dir: &Path, slug: &str, folder: &str) -> PathBuf {
    let root = dir.join(folder);
    std::fs::create_dir_all(&root).expect("a project folder");
    let mut repos = crate::registry::RegistryStore::default();
    repos.upsert(slug, &root.to_string_lossy());
    crate::registry::save_to(&repos, &dir.join("repos.toml")).expect("a registry");
    root
}

fn make_vault(checkout: &Path, store: &Path) {
    let payload = serde_json::json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = vault::run(VaultVerb::Create, checkout, store, &payload);
    assert_eq!(made["status"], "ok", "{made}");
}

/// An in-memory provider that holds one version of a vault with the entry `.env`.
fn storage_with_a_copy(store: &Path) -> (Arc<dyn CloudStorage>, Vec<u8>) {
    let source = store.join("source");
    std::fs::create_dir_all(&source).expect("a source folder");
    make_vault(&source, store);
    std::fs::write(source.join(".env"), b"KEY=value\n").expect("a file");
    let add = serde_json::json!({ "path": ".env" });
    let added = vault::run(VaultVerb::Add, &source, store, &add);
    assert_eq!(added["status"], "ok", "{added}");
    let bytes = std::fs::read(source.join(vault::FILE_NAME)).expect("the vault");
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    let space = Space::new("vaults").expect("the vaults space");
    let label = serde_json::json!({
        "version": 1,
        "label": {"folder": "source", "remote": null},
        "origin_host": "Host-A",
        "created": "2026-12-13T10:00:00Z",
    });
    let meta_key = Key::new(&format!("{COPY}/meta.json")).expect("a key");
    let label = serde_json::to_vec(&label).expect("JSON");
    storage
        .create(&space, &meta_key, &label, &Meta::default())
        .expect("a meta.json");
    let key = Key::new(&format!("{COPY}/versions/{VERSION}")).expect("a key");
    let pairs = [("host", "host-a"), ("parent", "")]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .into();
    let meta = Meta::new(pairs).expect("a meta");
    storage
        .create(&space, &key, &bytes, &meta)
        .expect("a version");
    (Arc::new(storage), bytes)
}

/// The two daemons: the peer serves `REPO` with an open vault; the main holds the copy.
struct Scene {
    _dirs: (tempfile::TempDir, tempfile::TempDir),
    main: axum::Router,
    main_store: PathBuf,
    peer_store: PathBuf,
    /// How many installs the peer was asked for.
    peer_installs: Arc<AtomicUsize>,
    project: PathBuf,
    grant: String,
    copy_bytes: Vec<u8>,
}

impl Scene {
    async fn new() -> Scene {
        let peer_dir = tempfile::tempdir().expect("a temp dir");
        let project = register(peer_dir.path(), REPO, "project");
        make_vault(&project, peer_dir.path());
        let grant = vault::make_grant(peer_dir.path(), &project).expect("a grant");
        let peer_installs = Arc::new(AtomicUsize::new(0));
        let peer = daemon(peer_dir.path(), (PEER_ID, "Peer-Host"), None).layer(
            axum::middleware::from_fn_with_state(Arc::clone(&peer_installs), count_installs),
        );
        let main_dir = tempfile::tempdir().expect("a temp dir");
        register(main_dir.path(), "owner/here", "here");
        announce(main_dir.path(), PEER_ID, serve(peer).await);
        let (storage, copy_bytes) = storage_with_a_copy(main_dir.path());
        let main = daemon(main_dir.path(), (MAIN_ID, "Main-Host"), Some(storage));
        Scene {
            main,
            main_store: main_dir.path().to_path_buf(),
            peer_store: peer_dir.path().to_path_buf(),
            peer_installs,
            project,
            grant,
            copy_bytes,
            _dirs: (peer_dir, main_dir),
        }
    }

    /// The main daemon keeps the peer's grant of the checkout of `REPO`.
    fn keep_grant(&self) {
        let at = PeerCheckout {
            peer: PEER_ID.into(),
            slug: REPO.into(),
            checkout: String::new(),
        };
        let kept = Kept::in_store(&self.main_store);
        kept.keep(at, self.grant.clone()).expect("a kept grant");
    }

    fn peer_vault(&self) -> Vec<u8> {
        std::fs::read(self.project.join(vault::FILE_NAME)).expect("the peer vault")
    }

    /// The backups an install kept beside the peer vault.
    fn backups(&self) -> Vec<PathBuf> {
        let prefix = format!("{}.bak-", vault::FILE_NAME);
        std::fs::read_dir(&self.project)
            .expect("the checkout")
            .map(|e| e.expect("an entry").path())
            .filter(|path| {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                name.is_some_and(|n| n.starts_with(&prefix))
            })
            .collect()
    }

    async fn ask(&self, req: Request<Body>) -> (StatusCode, serde_json::Value) {
        let response = self.main.clone().oneshot(req).await.expect("an answer");
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .expect("the body");
        let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
        (status, json)
    }
}

/// Counts in `installs` each install a main daemon asks of the peer.
async fn count_installs(
    axum::extract::State(installs): axum::extract::State<Arc<AtomicUsize>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if req.uri().path() == "/api/cloud-storage/main/install" {
        installs.fetch_add(1, Ordering::SeqCst);
    }
    next.run(req).await
}

fn post(uri: &str, body: &serde_json::Value, headers: &[(&str, &str)]) -> Request<Body> {
    let mut req = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    req.body(Body::from(body.to_string())).expect("a request")
}

fn install_on_the_peer() -> serde_json::Value {
    serde_json::json!({ "copy": COPY, "version": VERSION, "repo": REPO, "daemon_id": PEER_ID })
}

#[tokio::test]
async fn an_install_into_a_peer_checkout_goes_through_the_main_daemon() {
    let scene = Scene::new().await;
    scene.keep_grant();
    let old = scene.peer_vault();
    let req = post("/api/cloud-storage/install", &install_on_the_peer(), &[]);
    let (status, installed) = scene.ask(req).await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    assert_eq!(scene.peer_vault(), scene.copy_bytes);
    let kept = scene.backups();
    assert_eq!(kept.len(), 1, "the dated backup is on the peer: {kept:?}");
    assert_eq!(std::fs::read(&kept[0]).expect("the backup"), old);
}

#[tokio::test]
async fn an_entry_restored_into_a_peer_checkout_reaches_the_peer() {
    let scene = Scene::new().await;
    scene.keep_grant();
    let open = serde_json::json!({ "copy": COPY, "version": VERSION, "password": PASSWORD });
    let (status, opened) = scene
        .ask(post("/api/cloud-storage/open", &open, &[LOOPBACK]))
        .await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    let entry = serde_json::json!({
        "copy": COPY, "version": VERSION, "entry": ".env", "repo": REPO, "daemon_id": PEER_ID,
    });
    let req = post("/api/cloud-storage/restore-entry", &entry, &[LOOPBACK]);
    let (status, restored) = scene.ask(req).await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["restored"], true, "{restored}");
    let written = std::fs::read(scene.project.join(".env")).expect("the restored entry");
    assert_eq!(written, b"KEY=value\n");
}

#[tokio::test]
async fn a_bearer_cannot_install_into_a_peer_checkout() {
    let scene = Scene::new().await;
    scene.keep_grant();
    let before = scene.peer_vault();
    let bearer = ("authorization", "Bearer the-daemon-token");
    let req = post(
        "/api/cloud-storage/install",
        &install_on_the_peer(),
        &[bearer],
    );
    assert_eq!(scene.ask(req).await.0, StatusCode::FORBIDDEN);
    assert_eq!(scene.peer_vault(), before);
    assert_eq!(
        scene.backups(),
        Vec::<PathBuf>::new(),
        "nothing reached the peer"
    );
}

#[tokio::test]
async fn a_refused_peer_write_passes_its_status_on() {
    let scene = Scene::new().await;
    let before = scene.peer_vault();
    let req = post("/api/cloud-storage/install", &install_on_the_peer(), &[]);
    assert_eq!(scene.ask(req).await.0, StatusCode::FORBIDDEN);
    assert_eq!(scene.peer_vault(), before);
    assert_eq!(
        scene.peer_installs.load(Ordering::SeqCst),
        1,
        "the peer was asked"
    );
}

/// A peer with its own connection: its vault list says so.
async fn peer_with_its_own_connection(main_store: &Path) {
    let list = serde_json::json!({
        "vault_space": true, "own_connection": true, "host": "Own-Host", "main": null,
        "vaults": [],
    });
    let repos = serde_json::json!([{ "id": "owner/own", "path": "/home/own", "reachable": true }]);
    let app = axum::Router::new()
        .route(
            "/api/cloud-storage/main/vaults",
            axum::routing::get(move || std::future::ready(axum::Json(list.clone()))),
        )
        .route(
            "/api/repos",
            axum::routing::get(move || std::future::ready(axum::Json(repos.clone()))),
        );
    announce(main_store, OWN_ID, serve(app).await);
}

#[tokio::test]
async fn the_targets_list_peer_checkouts_with_their_host() {
    let scene = Scene::new().await;
    let mut repos = crate::registry::load_from(&scene.peer_store.join("repos.toml"))
        .expect("the peer registry");
    let widget = scene.peer_store.join("widget");
    std::fs::create_dir_all(&widget).expect("a project folder");
    repos.upsert("path-9f2a1c", &widget.to_string_lossy());
    crate::registry::save_to(&repos, &scene.peer_store.join("repos.toml")).expect("a registry");
    peer_with_its_own_connection(&scene.main_store).await;
    let req = Request::builder()
        .uri("/api/cloud-storage/targets")
        .body(Body::empty())
        .expect("a request");
    let (status, reply) = scene.ask(req).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let targets = reply["targets"].as_array().expect("a target list");
    let row = |daemon_id: serde_json::Value, host: &str, (repo, label): (&str, &str)| {
        let row = serde_json::json!({
            "daemon_id": daemon_id, "host": host, "repo": repo, "label": label,
        });
        row
    };
    let text = |t: &serde_json::Value, key: &str| t[key].as_str().unwrap_or("").to_owned();
    let rows: Vec<serde_json::Value> = targets
        .iter()
        .map(|t| {
            let (repo, label) = (text(t, "repo"), text(t, "label"));
            row(t["daemon_id"].clone(), &text(t, "host"), (&repo, &label))
        })
        .collect();
    let peer = serde_json::Value::String(PEER_ID.into());
    let expected = vec![
        row(
            serde_json::Value::Null,
            "Main-Host",
            ("owner/here", "owner/here"),
        ),
        row(peer.clone(), "Peer-Host", (REPO, REPO)),
        row(peer, "Peer-Host", ("path-9f2a1c", "widget")),
    ];
    assert_eq!(rows, expected, "{reply}");
    golden::check("api-cloud-storage-targets", reply, &[]);
}
