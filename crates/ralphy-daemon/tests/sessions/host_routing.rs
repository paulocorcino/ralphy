//! Session host isolation across registry aliases.

use ralphy_daemon::registry;
use tokio_tungstenite::tungstenite::Message;

use super::console_reattach::{http_request, read_until, serve_registry, terminal};
use crate::page::{self, Channel as Ws};

const LOCAL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const PEER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

async fn peer_daemons(local: &std::path::Path, remote: &std::path::Path) -> (u16, u16) {
    use ralphy_daemon::peer::{self, PeerDescriptor};
    let mut store = registry::RegistryStore::default();
    store.upsert("path-peer", &remote.to_string_lossy());
    let registry = remote.join("repos.toml");
    registry::save_to(&store, &registry).expect("the peer fixture is valid");
    let peer_port = serve_registry(&registry, PEER).await;
    let mut local_store = registry::RegistryStore::default();
    local_store.upsert("unrelated", &local.to_string_lossy());
    let local_registry = local.join("repos.toml");
    registry::save_to(&local_store, &local_registry).expect("the peer fixture is valid");
    let descriptor = PeerDescriptor {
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
    };
    peer::write_descriptor(local, &descriptor).expect("the peer fixture is valid");
    let local_port = serve_registry(&local_registry, LOCAL).await;
    let mut reverse = descriptor;
    LOCAL.clone_into(&mut reverse.daemon_id);
    reverse.port = local_port;
    peer::write_descriptor(remote, &reverse).expect("the reverse peer is valid");
    (local_port, peer_port)
}

#[tokio::test]
async fn a_peer_rekey_keeps_colliding_session_ids_on_their_own_daemons() {
    for close_key in ["path-peer", "owner/peer"] {
        super::point_launcher_at_test_child();
        let local = tempfile::tempdir().expect("the fixture operation succeeds");
        let remote = tempfile::tempdir().expect("the fixture operation succeeds");
        let (local_port, peer_port) = peer_daemons(local.path(), remote.path()).await;
        let registry = remote.path().join("repos.toml");
        let mut store = registry::load_from(&registry).expect("the fixture operation succeeds");
        let _writers = launch_colliding(local_port, peer_port).await;
        let (_, body) = http_request(local_port, "GET", "/api/sessions").await;
        let before: [serde_json::Value; 3] =
            serde_json::from_str(&body).expect("the fixture operation succeeds");
        let [ref lent_before, ref own_before, ref peer_before] = before;
        assert_eq!(before.len(), 3, "{body}");
        assert_eq!(lent_before["id"], peer_before["id"]);
        assert_eq!(lent_before["daemon_id"], LOCAL);
        let lent_id = lent_before["id"]
            .as_u64()
            .expect("the fixture operation succeeds");
        let id = lent_before["id"]
            .as_u64()
            .expect("the fixture operation succeeds");
        assert!(store.rekey("path-peer", "owner/peer"));
        registry::save_to(&store, &registry).expect("the fixture operation succeeds");
        let (_, cold_body) = http_request(local_port, "GET", "/api/sessions?local=1").await;
        let cold: Vec<serde_json::Value> =
            serde_json::from_str(&cold_body).expect("the fixture operation succeeds");
        assert_eq!(
            cold.first().expect("the local fixture has two sessions"),
            lent_before,
            "a cold peer cache keeps the stored key"
        );
        let (status, _) = http_request(local_port, "GET", "/api/fleet").await;
        assert_eq!(status, 200);
        let (_, body) = http_request(local_port, "GET", "/api/sessions").await;
        let after: [serde_json::Value; 3] =
            serde_json::from_str(&body).expect("the fixture operation succeeds");
        let [ref lent_after, ref own_after, ref peer_after] = after;
        assert_eq!(after.len(), 3);
        assert_eq!(own_after, own_before);
        let mut lent_expected = lent_before.clone();
        lent_expected["repo"] = serde_json::json!(format!("{PEER}/owner/peer"));
        assert_eq!(lent_after, &lent_expected);
        let mut expected = peer_before.clone();
        expected["repo"] = serde_json::json!(format!("{PEER}/owner/peer"));
        assert_eq!(peer_after, &expected);
        attach_each_host(local_port, id).await;
        reject_other_hosts(local_port, id).await;
        let (_, unchanged) = http_request(local_port, "GET", "/api/sessions").await;
        assert_eq!(
            serde_json::from_str::<Vec<serde_json::Value>>(&unchanged)
                .expect("the fixture operation succeeds"),
            after
        );
        assert_eq!(
            http_request(
                local_port,
                "POST",
                &format!("/api/sessions/close?id={lent_id}&repo={PEER}/{close_key}&daemon={LOCAL}")
            )
            .await
            .0,
            200
        );
        let (_, remaining) = http_request(local_port, "GET", "/api/sessions").await;
        assert_eq!(
            serde_json::from_str::<Vec<serde_json::Value>>(&remaining)
                .expect("the fixture operation succeeds"),
            vec![own_before.clone(), peer_after.clone()]
        );
        let (status, body) = http_request(
            local_port,
            "POST",
            &format!("/api/sessions/close?id={id}&repo={PEER}/{close_key}&daemon={PEER}"),
        )
        .await;
        assert_eq!(status, 200, "{body}");
        let (_, body) = http_request(local_port, "GET", "/api/sessions").await;
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&body).expect("the fixture operation succeeds");
        assert_eq!(rows, vec![own_before.clone()]);
        assert_eq!(
            http_request(
                local_port,
                "POST",
                "/api/sessions/close?id=2&repo=unrelated"
            )
            .await
            .0,
            200
        );
    }
}

async fn attach_each_host(local_port: u16, id: u64) {
    for key in ["path-peer", "owner/peer"] {
        let repo = format!("{PEER}/{key}");
        for (host, marker, other) in [
            (LOCAL, "GOT:lent-only", "GOT:peer-only"),
            (PEER, "GOT:peer-only", "GOT:lent-only"),
        ] {
            for mode in ["watch", "ordinary", "takeover"] {
                let mut query = serde_json::json!({
                    "id": id, "repo": repo, "daemon": host,
                    "holder": if host == LOCAL { "local-holder" } else { "peer-holder" },
                });
                if mode == "watch" {
                    query
                        .as_object_mut()
                        .expect("the query is an object")
                        .insert("watch".into(), 1.into());
                }
                if mode == "takeover" {
                    query
                        .as_object_mut()
                        .expect("the query is an object")
                        .insert("takeover".into(), 1.into());
                }
                let mut channel = page::console(local_port, query).await;
                let output = read_until(&mut channel, marker, false).await;
                assert!(output.contains(marker), "{host} {mode}: {output:?}");
                assert!(!output.contains(other), "wrong host: {output:?}");
                channel
                    .close(None)
                    .await
                    .expect("the fixture operation succeeds");
            }
        }
    }
}

async fn reject_other_hosts(local_port: u16, id: u64) {
    for (host, repo, bad_id, status) in [
        (Some(LOCAL), format!("{PEER}/wrong"), id, 404),
        (Some(PEER), format!("{PEER}/wrong"), id, 404),
        (Some(PEER), format!("{LOCAL}/unrelated"), 2, 404),
        (Some("unknown"), format!("{PEER}/owner/peer"), id, 502),
        (Some(""), format!("{PEER}/owner/peer"), id, 502),
        (Some(LOCAL), format!("{PEER}/owner/peer"), 999, 404),
        (Some(PEER), format!("{PEER}/owner/peer"), 999, 404),
        (None, format!("{PEER}/owner/peer"), id, 409),
    ] {
        let destination = host.map_or(String::new(), |h| format!("&daemon={h}"));
        assert_eq!(
            http_request(
                local_port,
                "POST",
                &format!("/api/sessions/close?id={bad_id}&repo={repo}{destination}")
            )
            .await
            .0,
            status
        );
        let mut query = serde_json::json!({"id": bad_id, "repo": repo, "watch": 1});
        if let Some(host) = host {
            query
                .as_object_mut()
                .expect("the query is an object")
                .insert("daemon".into(), host.into());
        }
        let mut channel = page::console(local_port, query).await;
        while let Some(message) = channel.next().await {
            assert!(!matches!(
                message.expect("the fixture operation succeeds"),
                Message::Binary(_)
            ));
        }
        assert_eq!(channel.closed_reason(), Some("refused"));
    }
}

async fn launch_colliding(local_port: u16, peer_port: u16) -> [Ws; 3] {
    let mut remote_ws = page::console(
        peer_port,
        serde_json::json!({ "console": 1, "repo": "path-peer",
            "holder": "peer-holder", "record": "peer-console" }),
    )
    .await;
    remote_ws
        .send(terminal(b"peer-only\r"))
        .await
        .expect("the fixture operation succeeds");
    read_until(&mut remote_ws, "GOT:peer-only", true).await;
    let mut lent = page::console(
        local_port,
        serde_json::json!({
            "console": 1, "repo": format!("{PEER}/path-peer"),
            "record": "lent-console", "holder": "local-holder",
        }),
    )
    .await;
    lent.send(terminal(b"lent-only\r"))
        .await
        .expect("the fixture operation succeeds");
    read_until(&mut lent, "GOT:lent-only", true).await;
    let mut own = page::console(
        local_port,
        serde_json::json!({ "console": 1, "repo": "unrelated" }),
    )
    .await;
    own.send(terminal(b"local-only\r"))
        .await
        .expect("the fixture operation succeeds");
    read_until(&mut own, "GOT:local-only", true).await;
    [remote_ws, lent, own]
}
