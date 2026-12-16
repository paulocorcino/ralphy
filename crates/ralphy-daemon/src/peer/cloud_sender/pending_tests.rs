//! A main daemon sends what waited on its peer: a vault made after the sender started, and a
//! change the peer kept as waiting before the sender started.

use std::sync::Arc;
use std::time::Duration;

use super::tests::{
    becomes, connected, holder, shared, start_main, start_peer, versions, Peer, PeerSetup, FAST,
    MAIN_A, PEER_ID, REPO,
};
use super::{CloudSender, SendNow, Sends};
use crate::peer;
use crate::routes::PeerPollers;

const PASSWORD: &str = "cloud-sender-pending-password";

/// A peer with its switch on.
async fn peer_switched_on() -> Peer {
    start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await
}

/// The state file of `peer`.
fn peer_states(peer: &Peer) -> serde_json::Value {
    let path = peer.dir.path().join("cloud-vaults.json");
    let text = std::fs::read_to_string(path).expect("the state file");
    serde_json::from_str(&text).expect("JSON")
}

/// The vault id of the vault of `peer`.
fn peer_vault_id(peer: &Peer) -> String {
    let registry = peer.dir.path().join("repos.toml");
    let list =
        crate::vault::vault_list(&registry, peer.dir.path(), false, "peer").expect("a vault list");
    let listed = list.vaults.first().expect("the vault of the peer");
    listed.vault_id.clone().expect("a vault id")
}

/// Keeps the vault file of `project`, or its absence, as what the daemon of the store `dir`
/// last wrote, as the pick of the file on the disk does (ADR-0092 D2c).
pub(super) fn keep_the_disk(project: &std::path::Path, dir: &std::path::Path) {
    let disk = serde_json::json!({ "side": "disk" });
    let picked = crate::vault::run(crate::vault::VaultVerb::Pick, project, dir, &disk);
    assert_eq!(picked["status"], "ok", "{picked}");
}

/// Wait out a delay in which no other send must come.
async fn quiet() {
    tokio::time::sleep(Duration::from_millis(600)).await;
}

#[tokio::test]
async fn a_vault_created_on_a_peer_after_start_is_sent() {
    let peer = peer_switched_on().await;
    let vault = peer.project.join(crate::vault::FILE_NAME);
    std::fs::remove_file(&vault).expect("no vault to start with");
    keep_the_disk(&peer.project, peer.dir.path());
    let storage = connected();
    let main_dir = tempfile::tempdir().expect("a temp dir");
    peer::write_descriptor(main_dir.path(), &peer.descriptor).expect("the peer descriptor");
    let sender = CloudSender {
        storage: shared(&storage),
        peers_dir: main_dir.path().join("peers"),
        daemon_id: MAIN_A.to_owned(),
        pollers: Arc::new(PeerPollers::default()),
        timing: FAST,
        now: SendNow::default(),
    };
    let (mut sends, _inbox) = Sends::new(sender);
    sends.claim_round().await;
    let repo_ref = format!("{PEER_ID}/{REPO}");
    assert_eq!(holder(&peer).as_deref(), Some(MAIN_A), "the claim is taken");
    assert!(!sends.watcher.holds(&repo_ref), "no vault to watch yet");

    let payload = serde_json::json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = crate::vault::run(
        crate::vault::VaultVerb::Create,
        &peer.project,
        peer.dir.path(),
        &payload,
    );
    assert_eq!(made["status"], "ok", "{made}");
    sends.read_all().await;
    assert!(sends.watcher.holds(&repo_ref), "the new vault is watched");
    sends.stop();
    drop(main_dir);

    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    assert!(
        becomes(|| !versions(&storage).is_empty()).await,
        "a vault never sent is sent with no change"
    );
    quiet().await;
    assert_eq!(versions(&storage).len(), 1, "{:?}", versions(&storage));
    main.stop().await;
}

#[tokio::test]
async fn a_main_that_comes_back_sends_the_pending_change() {
    let peer = peer_switched_on().await;
    let id = peer_vault_id(&peer);
    let mut states = peer_states(&peer);
    states["vaults"][id.as_str()] = serde_json::json!({
        "state": "pending",
        "sent_at": null,
        "last_version": null,
        "error": null,
        "pending_since": "2026-12-13T08:00:00Z",
    });
    let path = peer.dir.path().join("cloud-vaults.json");
    std::fs::write(&path, states.to_string()).expect("write the state file");

    let storage = connected();
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    assert!(
        becomes(|| !versions(&storage).is_empty()).await,
        "the waiting change is sent"
    );
    let cleared = || peer_states(&peer)["vaults"][id.as_str()]["pending_since"].is_null();
    assert!(becomes(cleared).await, "{}", peer_states(&peer));
    quiet().await;
    assert_eq!(versions(&storage).len(), 1, "{:?}", versions(&storage));
    assert_eq!(peer_states(&peer)["vaults"][id.as_str()]["state"], "sent");
    main.stop().await;
}
