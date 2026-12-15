//! Two main daemons and one peer: only the holder of the cloud claim sends, another main
//! daemon takes the claim over once it ends, and an older peer is not watched.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::tests::{
    becomes, change_vault, connected, holder, shared, start_main, start_peer, vault_asks_of,
    versions, wait_for_claim, PeerSetup, MAIN_A, PEER_ID,
};
use super::{CloudSender, SendNow, Sends};
use crate::peer::{self, PeerDescriptor};
use crate::routes::PeerPollers;

const MAIN_B: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAB";

#[tokio::test]
async fn only_the_main_that_holds_the_claim_sends() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let (storage_a, storage_b) = (connected(), connected());
    let main_a = start_main(MAIN_A, &[&peer.descriptor], shared(&storage_a));
    wait_for_claim(&peer, MAIN_A).await;
    let main_b = start_main(MAIN_B, &[&peer.descriptor], shared(&storage_b));
    tokio::time::sleep(Duration::from_millis(300)).await;
    change_vault(&peer, b"1");
    assert!(
        becomes(|| !versions(&storage_a).is_empty()).await,
        "the holder sends"
    );
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(versions(&storage_a).len(), 1, "{:?}", versions(&storage_a));
    assert_eq!(
        versions(&storage_b),
        Vec::new(),
        "the other main sends nothing"
    );
    assert!(vault_asks_of(&peer, MAIN_A) > 0, "the asks are seen");
    assert_eq!(
        vault_asks_of(&peer, MAIN_B),
        0,
        "the other main asks for no bytes"
    );
    main_a.stop().await;
    main_b.stop().await;
}

#[tokio::test]
async fn another_main_sends_after_the_claim_ends() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let (storage_a, storage_b) = (connected(), connected());
    let main_a = start_main(MAIN_A, &[&peer.descriptor], shared(&storage_a));
    wait_for_claim(&peer, MAIN_A).await;
    let main_b = start_main(MAIN_B, &[&peer.descriptor], shared(&storage_b));
    main_a.stop().await;
    let four_minutes_ago = SystemTime::now() - Duration::from_mins(4);
    peer.claim
        .lock()
        .expect("the claim lock")
        .take(MAIN_A.to_owned(), four_minutes_ago);
    wait_for_claim(&peer, MAIN_B).await;
    change_vault(&peer, b"1");
    assert!(
        becomes(|| !versions(&storage_b).is_empty()).await,
        "the other main sends"
    );
    assert_eq!(holder(&peer).as_deref(), Some(MAIN_B));
    assert_eq!(versions(&storage_a), Vec::new());
    main_b.stop().await;
}

/// What an older peer was asked.
#[derive(Clone, Default)]
struct Asked {
    vault: Arc<AtomicUsize>,
    polls: Arc<AtomicUsize>,
}

/// A peer of an older version: it answers 404 to every cloud route of a main daemon and 200
/// to the others, and counts the asks for vault bytes and tree polls.
async fn older_peer() -> (Asked, PeerDescriptor) {
    let asked = Asked::default();
    let counted = asked.clone();
    let app = axum::Router::new().fallback(move |uri: axum::http::Uri| {
        let path = uri.path();
        if path == "/api/cloud-storage/main/vault" {
            counted.vault.fetch_add(1, Ordering::SeqCst);
        }
        if path == "/api/peer/tree/poll" {
            counted.polls.fetch_add(1, Ordering::SeqCst);
        }
        let status = if path.starts_with("/api/cloud-storage/main") {
            axum::http::StatusCode::NOT_FOUND
        } else {
            axum::http::StatusCode::OK
        };
        std::future::ready(status)
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let port = listener.local_addr().expect("the bound address").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let descriptor = PeerDescriptor {
        daemon_id: PEER_ID.into(),
        name: "older".into(),
        avatar: String::new(),
        address: "127.0.0.1".into(),
        port,
        environment: "WSL: Ubuntu".into(),
        os: String::new(),
        token: "peer-token".into(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    };
    (asked, descriptor)
}

#[tokio::test]
async fn an_older_peer_that_answers_404_gets_no_send() {
    let (asked, descriptor) = older_peer().await;
    let dir = tempfile::tempdir().expect("a temp dir");
    peer::write_descriptor(dir.path(), &descriptor).expect("the peer descriptor");
    let sender = CloudSender {
        storage: connected(),
        peers_dir: dir.path().join("peers"),
        daemon_id: MAIN_A.to_owned(),
        pollers: Arc::new(PeerPollers::default()),
        timing: super::tests::FAST,
        now: SendNow::default(),
    };
    let (mut sends, _inbox) = Sends::new(sender.clone());
    sends.claim_round().await;
    sends.read_all().await;
    let peer = sends.peers.get(PEER_ID).expect("the peer is kept");
    assert_eq!(peer.claimed, super::claim::Claimed::OldPeer);
    assert!(peer.watched.is_empty(), "the peer is not watched");
    sends.stop();
    let main = start_main(MAIN_A, &[&descriptor], Arc::clone(&sender.storage));
    tokio::time::sleep(Duration::from_millis(600)).await;
    main.stop().await;
    assert_eq!(asked.vault.load(Ordering::SeqCst), 0, "no bytes are asked");
    assert_eq!(
        asked.polls.load(Ordering::SeqCst),
        0,
        "no folder is watched"
    );
}
