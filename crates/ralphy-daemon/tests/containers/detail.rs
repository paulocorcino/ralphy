//! What the detail route answers for one container.

use axum::http::StatusCode;
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use serde_json::json;

use crate::live::{next, only_events, serve, DOCKER, PATIENCE};
use crate::page::{self, Channel};
use crate::{Daemon, Fake, DAEMON_ID};

/// The first container of the fixture `docker`.
pub(crate) fn database() -> String {
    "a".repeat(64)
}

fn path(engine: &str, id: &str) -> String {
    format!("/api/containers/detail?daemon={DAEMON_ID}&engine={engine}&id={id}")
}

#[tokio::test]
async fn the_detail_reply_keeps_its_shape() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    let (status, reply) = daemon.get(&path(DOCKER, &database()), None).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert!(!reply.to_string().contains("forbidden"), "{reply}");
    crate::golden::check("api-containers-detail", reply, &[]);
}

#[tokio::test]
async fn a_detail_that_is_not_read_says_why() {
    let id = database();
    let refusing = Fake::new("docker", "1.44");
    let refusing = refusing.with("--status", &format!("/containers/{id}/json=503"));
    let docker = Fake::new("docker", "1.44");
    let gone = "f".repeat(64);
    let rows = [
        (&docker, DOCKER, &gone, json!({ "state": "no-container" })),
        (&docker, "another", &id, json!({ "state": "no-engine" })),
        (
            &refusing,
            DOCKER,
            &id,
            json!({
                "state": "not-read",
                "failure": { "state": "not-reachable", "reason": "refused" },
            }),
        ),
    ];
    for (fake, engine, id, mut wanted) in rows {
        let daemon = Daemon::new([fake.place()], AuthState::localhost());
        let (status, reply) = daemon.get(&path(engine, id), None).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        wanted["daemon"] = json!(DAEMON_ID);
        wanted["engine"] = json!(engine);
        wanted["id"] = json!(id);
        assert_eq!(reply, wanted);
    }
}

#[tokio::test]
async fn a_detail_of_a_view_that_is_off_calls_no_engine() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    daemon.switch(false).await;
    let (_, reply) = daemon.get(&path(DOCKER, &database()), None).await;
    assert_eq!(reply["state"], "off", "{reply}");
    assert_eq!(engine.log(), "");
}

#[tokio::test]
async fn a_malformed_id_is_refused_before_the_engine() {
    let engine = Fake::new("docker", "1.44").with_logs();
    let (daemon, port) = serve([&engine], only_events()).await;
    let id = database();
    let rows = [
        (DOCKER, "shop-db-1"),
        (DOCKER, "..%2F..%2Finfo"),
        (DOCKER, ""),
        ("..%2Fx", id.as_str()),
        ("", id.as_str()),
    ];
    for (engine_id, id) in rows {
        let (status, body) = daemon.get(&path(engine_id, id), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{engine_id} {id}: {body}");
        assert_eq!(body["failure"]["code"], "containers-bad-target");
        let mut channel = log_channel(port, engine_id, id).await;
        let end = tokio::time::timeout(PATIENCE, channel.next()).await;
        assert!(end.is_ok(), "the channel ends: {engine_id} {id}");
        assert_eq!(channel.closed_reason(), Some("refused"), "{engine_id} {id}");
    }
    let (status, _) = daemon.get("/api/containers/detail", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "an ID that is not there");
    assert_eq!(engine.log(), "", "no engine is asked");

    engine.print("out hello\n");
    let mut channel = log_channel(port, DOCKER, &id).await;
    let lines = next(&mut channel, "containers.log", PATIENCE).await;
    assert!(lines.is_some(), "a good ID reaches the engine");
}

#[tokio::test]
async fn a_machine_client_reads_the_detail_of_this_daemon_only() {
    let engine = Fake::new("docker", "1.44");
    let token = "peer-token";
    let policy = AuthPolicy::Bearer(token.to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let daemon = Daemon::new([engine.place()], auth);
    let own = path(DOCKER, &database());
    let (status, _) = daemon.get(&own, Some("wrong")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let other = own.replace(DAEMON_ID, "01BX5ZZKBKACTAV9WEVGEMMVRZ");
    let (status, _) = daemon.get(&other, Some(token)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(engine.log(), "", "a refused caller asks no engine");

    let (status, reply) = daemon.get(&own, Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(reply["state"], "ready", "{reply}");
}

/// A page's follow of the log of one container.
pub(crate) async fn log_channel(port: u16, engine: &str, id: &str) -> Channel {
    let socket = page::connect(port).await;
    let ask = json!({ "level": "logs", "engine": engine, "id": id });
    Channel::open(socket, "containers", ask).await
}
