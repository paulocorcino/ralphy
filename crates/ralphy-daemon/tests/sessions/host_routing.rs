//! Session host isolation across registry aliases.

use ralphy_daemon::registry;
use tokio_tungstenite::tungstenite::Message;

use super::console_reattach::{http_request, read_until, serve_registry, terminal, watch_marker};
use crate::page;

async fn peer_daemons(local: &std::path::Path, remote: &std::path::Path) -> (u16, u16) {
    use ralphy_daemon::peer::{self, PeerDescriptor};
    const LOCAL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    const PEER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
    let mut store = registry::RegistryStore::default();
    store.upsert("path-peer", &remote.to_string_lossy());
    let registry = remote.join("repos.toml");
    registry::save_to(&store, &registry).expect("the peer fixture is valid");
    let peer_port = serve_registry(&registry, PEER).await;
    let mut local_store = registry::RegistryStore::default();
    local_store.upsert("unrelated", &local.to_string_lossy());
    let local_registry = local.join("repos.toml");
    registry::save_to(&local_store, &local_registry).expect("the peer fixture is valid");
    peer::write_descriptor(
        local,
        &PeerDescriptor {
            daemon_id: PEER.to_owned(),
            name: "peer".to_owned(),
            avatar: String::new(),
            address: "127.0.0.1".to_owned(),
            port: peer_port,
            environment: "Linux".to_owned(),
            os: String::new(),
            token: "peer-token".to_owned(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            nudge: Some(peer::NudgeSpec {
                distro: "test-distro".to_owned(),
                unit: "ralphy".to_owned(),
            }),
            tunnel: None,
        },
    )
    .expect("the peer fixture is valid");
    let local_port = serve_registry(&local_registry, LOCAL).await;
    (local_port, peer_port)
}

#[tokio::test]
async fn a_peer_rekey_keeps_colliding_session_ids_on_their_own_daemons() {
    const LOCAL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    const PEER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
    super::point_launcher_at_test_child();
    let local = tempfile::tempdir().unwrap();
    let remote = tempfile::tempdir().unwrap();
    let (local_port, peer_port) = peer_daemons(local.path(), remote.path()).await;
    let registry = remote.path().join("repos.toml");
    let mut store = registry::load_from(&registry).unwrap();
    let mut own = page::console(
        local_port,
        serde_json::json!({ "console": 1, "repo": "unrelated" }),
    )
    .await;
    own.send(terminal(b"local-only\r")).await.unwrap();
    read_until(&mut own, "GOT:local-only", true).await;
    let mut remote_ws = page::console(
        peer_port,
        serde_json::json!({ "console": 1, "repo": "path-peer" }),
    )
    .await;
    remote_ws.send(terminal(b"peer-only\r")).await.unwrap();
    read_until(&mut remote_ws, "GOT:peer-only", true).await;
    let mut lent = page::console(
        local_port,
        serde_json::json!({
            "console": 1, "repo": format!("{PEER}/path-peer"), "record": "lent-console",
        }),
    )
    .await;
    lent.send(terminal(b"lent-only\r")).await.unwrap();
    read_until(&mut lent, "GOT:lent-only", true).await;
    let (_, body) = http_request(local_port, "GET", "/api/sessions").await;
    let before: Vec<serde_json::Value> = serde_json::from_str(&body).unwrap();
    assert_eq!(before.len(), 3, "{body}");
    assert_eq!(before[0]["id"], before[2]["id"]);
    assert_eq!(before[1]["daemon_id"], LOCAL);
    let lent_id = before[1]["id"].as_u64().unwrap();
    let id = before[0]["id"].as_u64().unwrap();
    assert!(store.rekey("path-peer", "owner/peer"));
    registry::save_to(&store, &registry).unwrap();
    let (_, cold_body) = http_request(local_port, "GET", "/api/sessions?local=1").await;
    let cold: Vec<serde_json::Value> = serde_json::from_str(&cold_body).unwrap();
    assert_eq!(cold[1], before[1], "a cold peer cache keeps the stored key");
    let (status, _) = http_request(local_port, "GET", "/api/fleet").await;
    assert_eq!(status, 200);
    let (_, body) = http_request(local_port, "GET", "/api/sessions").await;
    let after: Vec<serde_json::Value> = serde_json::from_str(&body).unwrap();
    assert_eq!(after.len(), 3);
    assert_eq!(after[0], before[0]);
    let mut lent_expected = before[1].clone();
    lent_expected["repo"] = serde_json::json!(format!("{PEER}/owner/peer"));
    assert_eq!(after[1], lent_expected);
    let mut expected = before[2].clone();
    expected["repo"] = serde_json::json!(format!("{PEER}/owner/peer"));
    assert_eq!(after[2], expected);
    for key in ["path-peer", "owner/peer"] {
        let repo = format!("{PEER}/{key}");
        let output = watch_marker(local_port, id, &repo, "GOT:peer-only").await;
        assert!(!output.contains("GOT:local-only"));
        watch_marker(local_port, lent_id, &repo, "GOT:lent-only").await;
    }
    assert_eq!(
        http_request(
            local_port,
            "POST",
            &format!("/api/sessions/close?id={lent_id}&repo={PEER}/owner/peer")
        )
        .await
        .0,
        200
    );
    let (status, body) = http_request(
        local_port,
        "POST",
        &format!("/api/sessions/close?id={id}&repo={PEER}/owner/peer"),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, body) = http_request(local_port, "GET", "/api/sessions").await;
    let rows: Vec<serde_json::Value> = serde_json::from_str(&body).unwrap();
    assert_eq!(rows, vec![before[0].clone()]);
    assert_eq!(
        http_request(
            local_port,
            "POST",
            &format!("/api/sessions/close?id={id}&repo=unrelated")
        )
        .await
        .0,
        200
    );
}
