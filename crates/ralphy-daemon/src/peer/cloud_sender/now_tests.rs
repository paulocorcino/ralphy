//! A send the operator asks for now: sent at once for a peer the sender serves, refused with
//! no ask for bytes for a peer it does not serve, and reached from the vault modal of a peer.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{header, Request};
use axum::Router;
use http_body_util::BodyExt;
use ralphy_cloud_storage::CloudStorage;
use tower::ServiceExt;

use super::tests::{
    connected, quiet, shared, shutdown, start_main, start_peer, vault_asks_of, versions,
    wait_for_claim, Peer, PeerSetup, MAIN_A, PASSWORD, PEER_ID, REPO,
};
use crate::routes::{router_with_cloud_claim, store_identity, RouterDependencies};
use crate::{attention, auth, identity, mux, peer, session, StorePaths};

#[tokio::test]
async fn a_send_asked_for_now_sends_an_unchanged_vault_at_once() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let storage = connected();
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    wait_for_claim(&peer, MAIN_A).await;
    assert_eq!(
        versions(&storage),
        Vec::new(),
        "nothing changed, nothing sent"
    );
    assert!(main.now.send(PEER_ID, REPO, None).await, "the send ends");
    assert_eq!(versions(&storage).len(), 1, "{:?}", versions(&storage));
    main.stop().await;
}

#[tokio::test]
async fn a_send_asked_for_now_is_refused_for_a_peer_the_sender_does_not_serve() {
    let off = start_peer(PeerSetup::default()).await;
    let storage = connected();
    let main = start_main(MAIN_A, &[&off.descriptor], shared(&storage));
    wait_for_claim(&off, MAIN_A).await;
    assert!(
        !main.now.send(PEER_ID, REPO, None).await,
        "the switch is off"
    );
    assert!(
        !main.now.send(PEER_ID, "other/repo", None).await,
        "no such vault"
    );
    quiet().await;
    assert_eq!(
        vault_asks_of(&off, MAIN_A),
        0,
        "the peer is not asked for bytes"
    );
    assert_eq!(versions(&storage), Vec::new());
    main.stop().await;
}

/// A main daemon `MAIN_A` with `storage` whose peers folder holds `peer`: its router, which
/// starts its sender for peers, and the store it keeps.
fn main_router(peer: &Peer, storage: Arc<dyn CloudStorage>) -> (tempfile::TempDir, Router) {
    let dir = tempfile::tempdir().expect("a temp dir");
    peer::write_descriptor(dir.path(), &peer.descriptor).expect("the peer descriptor");
    let registry = dir.path().join("repos.toml");
    let dependencies = RouterDependencies {
        auth: auth::AuthState::localhost(),
        roster_locator: Arc::new(session::Agent::locate_program),
        page_sockets: mux::Sockets::default(),
        operations: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        engines: ralphy_containers::EngineSearch::default(),
        cloud_storage: Some(storage),
    };
    let me = identity::Identity {
        id: MAIN_A.parse().expect("a ulid"),
        name: "Main-Host".into(),
        avatar: "🦊".into(),
    };
    let (app, _) = router_with_cloud_claim(
        store_identity(Some(me), &registry),
        registry,
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), attention::tick::EVERY),
        (shutdown(), dependencies),
    );
    (dir, app)
}

#[tokio::test]
async fn send_in_the_vault_modal_of_a_peer_sends_through_the_main_daemon_at_once() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let storage = connected();
    let (_main, app) = main_router(&peer, shared(&storage));
    wait_for_claim(&peer, MAIN_A).await;
    let repo = format!("{PEER_ID}/{REPO}");
    let opened = command(
        &app,
        "vault.open",
        serde_json::json!({ "repo": repo, "password": PASSWORD }),
    )
    .await;
    assert_eq!(
        opened["status"], "ok",
        "the modal opens the vault: {opened}"
    );
    let reply = command(
        &app,
        "vault.cloud.send",
        serde_json::json!({ "repo": repo }),
    )
    .await;
    assert_eq!(versions(&storage).len(), 1, "{reply}");
    assert_eq!(
        reply["cloud"]["state"], "sent",
        "the modal reads the new state: {reply}"
    );
}

/// The reply of `app` to the command `verb` with `payload`, from the browser on this host.
async fn command(app: &Router, verb: &str, payload: serde_json::Value) -> serde_json::Value {
    let body = serde_json::json!({ "id": 1, "verb": verb, "payload": payload });
    let request = Request::builder()
        .method("POST")
        .uri("/api/command")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::HOST, "127.0.0.1")
        .body(Body::from(body.to_string()))
        .expect("a request");
    let response = app.clone().oneshot(request).await.expect("a response");
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("a body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("JSON")
}
