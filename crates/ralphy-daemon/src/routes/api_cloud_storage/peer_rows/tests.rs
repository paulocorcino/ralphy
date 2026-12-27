//! The peer rows of `GET /api/cloud-storage` over fake peers on loopback, one per state, and the
//! vault space switch of a real peer daemon written through the main daemon.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use ralphy_cloud_storage::{CloudStorage, InMemory};
use tower::ServiceExt;

use crate::routes::{router_ticking_every, store_identity, RouterDependencies};
use crate::tests::golden;
use crate::{attention, auth, identity, mux, peer, session, StorePaths};

const MAIN_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAA";
const SERVED_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB1";
const OWN_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB2";
const HELD_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB3";
const GONE_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB4";
const OLDER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB5";
const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB6";
const STRANGER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FB7";

fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// A daemon router over a store in `dir`, with the id `id`.
fn daemon(dir: &Path, id: &str, storage: Option<Arc<dyn CloudStorage>>) -> axum::Router {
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
        name: "Main-Host".into(),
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

/// The main daemon, connected to an in-memory provider.
fn main_daemon(dir: &Path) -> axum::Router {
    let storage = InMemory::new();
    storage.connect().expect("the in-memory adapter connects");
    daemon(dir, MAIN_ID, Some(Arc::new(storage)))
}

async fn serve(app: axum::Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let port = listener.local_addr().expect("the bound address").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

/// A loopback port that nobody listens on.
async fn closed_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    listener.local_addr().expect("the bound address").port()
}

/// Writes the descriptor of the peer `id`, named `name`, on loopback `port` into `store`.
fn announce(store: &Path, (id, name): (&str, &str), port: u16) {
    let descriptor = peer::PeerDescriptor {
        daemon_id: id.into(),
        name: name.into(),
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

/// A fake peer whose vault list is `list`.
async fn listing(list: serde_json::Value) -> u16 {
    let app = axum::Router::new().route(
        "/api/cloud-storage/main/vaults",
        axum::routing::get(move || std::future::ready(axum::Json(list.clone()))),
    );
    serve(app).await
}

/// A vault list with no connection of its own, held by `main`.
fn vault_list(main: Option<&str>, own_connection: bool) -> serde_json::Value {
    serde_json::json!({
        "vault_space": true, "own_connection": own_connection, "host": "Peer-Host",
        "main": main,
        "vaults": [{
            "repo": "owner/project", "checkout": null, "rel": "", "folder": "project",
            "remote": null, "vault_id": "0b8c6f3e-2d4a-4f6b-9c1e-7a5d3b2e1f00", "size": 1024,
            "hash": "ab", "state": "sent", "sent_at": "2026-12-14T09:00:00Z", "error": null,
            "last_version": "20261214T090000Z-peer-host-0000abcd.vault", "sent_hash": "ab",
            "pending_since": null,
        }],
    })
}

fn request(method: &str, uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("a request")
}

async fn ask(app: &axum::Router, req: Request<Body>) -> (StatusCode, serde_json::Value) {
    let response = app.clone().oneshot(req).await.expect("an answer");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .expect("the body");
    let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

/// The `cloud` object of each peer row of `reply`, by the peer's name.
fn clouds(reply: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    let peers = reply["peers"].as_array().expect("a peer list");
    peers
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap_or("").to_owned(),
                p["cloud"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn each_peer_cloud_state_has_its_row() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let store = dir.path();
    let served = listing(vault_list(Some(MAIN_ID), false)).await;
    announce(store, (SERVED_ID, "Desktop"), served);
    let own = listing(vault_list(None, true)).await;
    announce(store, (OWN_ID, "Laptop"), own);
    let held = listing(vault_list(Some(OWN_ID), false)).await;
    announce(store, (HELD_ID, "Server"), held);
    announce(store, (GONE_ID, "Tablet"), closed_port().await);
    let older = serve(axum::Router::new()).await;
    announce(store, (OLDER_ID, "Ubuntu"), older);
    let main = main_daemon(store);

    let (status, reply) = ask(&main, request("GET", "/api/cloud-storage", "")).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let vault = serde_json::json!({
        "folder": "project", "state": "sent", "sent_at": "2026-12-14T09:00:00Z", "error": null,
    });
    let expected = vec![
        (
            "Desktop".to_owned(),
            serde_json::json!({"state": "served", "vault_space": true, "vaults": [vault]}),
        ),
        (
            "Laptop".to_owned(),
            serde_json::json!({"state": "own-connection"}),
        ),
        (
            "Server".to_owned(),
            serde_json::json!({"state": "sent-by", "main": "Laptop"}),
        ),
        (
            "Tablet".to_owned(),
            serde_json::json!({"state": "no-answer"}),
        ),
        ("Ubuntu".to_owned(), serde_json::json!({"state": "update"})),
    ];
    assert_eq!(clouds(&reply), expected, "{reply}");
    golden::check("api-cloud-storage", reply, &[]);
}

/// The vault space switch of `app`, as its own state says.
async fn own_switch(app: &axum::Router) -> serde_json::Value {
    let (status, state) = ask(app, request("GET", "/api/cloud-storage?local=1", "")).await;
    assert_eq!(status, StatusCode::OK, "{state}");
    state["vault_space"].clone()
}

#[tokio::test]
async fn the_switch_of_a_peer_is_written_on_the_peer() {
    let peer_dir = tempfile::tempdir().expect("a temp dir");
    let peer = daemon(peer_dir.path(), PEER_ID, None);
    let main_dir = tempfile::tempdir().expect("a temp dir");
    announce(
        main_dir.path(),
        (PEER_ID, "Ubuntu"),
        serve(peer.clone()).await,
    );
    let main = main_daemon(main_dir.path());

    let body = serde_json::json!({ "vaults": true, "daemon_id": PEER_ID }).to_string();
    let (status, set) = ask(&main, request("POST", "/api/cloud-storage/space", &body)).await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(set, serde_json::json!({"vault_space": true}));
    assert_eq!(own_switch(&peer).await, true, "the peer's own switch is on");
    assert_eq!(
        own_switch(&main).await,
        false,
        "this daemon's switch stays off"
    );
    let (_, reply) = ask(&main, request("GET", "/api/cloud-storage", "")).await;
    assert_eq!(reply["peers"][0]["cloud"]["vault_space"], true, "{reply}");
}

#[tokio::test]
async fn a_switch_for_an_unknown_peer_is_not_found() {
    let main_dir = tempfile::tempdir().expect("a temp dir");
    let main = main_daemon(main_dir.path());
    let body = serde_json::json!({ "vaults": true, "daemon_id": STRANGER_ID }).to_string();
    let (status, _) = ask(&main, request("POST", "/api/cloud-storage/space", &body)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(own_switch(&main).await, false);
    assert!(!main_dir.path().join("cloud-vaults.json").exists());
}
