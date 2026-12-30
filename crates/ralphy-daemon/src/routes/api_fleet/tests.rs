//! `fleet_route` when a peer answers its handshake but not with a repo list
//! this daemon can use.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use http_body_util::BodyExt;

use super::*;

/// What the stub peer serves on `/api/repos`.
const GOOD: u8 = 0;
const REFUSED: u8 = 1;
const UNREADABLE: u8 = 2;

/// A peer that always answers its handshake and serves `/api/repos` as
/// `mode` says. The refusal carries a valid list of another repo, so a
/// daemon that reads a refused body would show that repo.
async fn serve_peer(mode: Arc<AtomicU8>) -> (u16, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hello = || async {
        Json(serde_json::json!({
            "protocol_version": peer::PEER_PROTOCOL_VERSION,
            "environment": "WSL: Debian-12",
        }))
    };
    let repos = move || {
        let mode = mode.load(Ordering::SeqCst);
        async move {
            let row = |slug: &str| {
                serde_json::json!([{
                    "id": slug, "path": "/home/p/x", "reachable": true
                }])
            };
            match mode {
                GOOD => Json(row("owner/theirs")).into_response(),
                REFUSED => {
                    (StatusCode::SERVICE_UNAVAILABLE, Json(row("owner/refused"))).into_response()
                }
                _ => "not a repo list".into_response(),
            }
        }
    };
    let stub = Router::new()
        .route("/api/peer/hello", get(hello))
        .route("/api/repos", get(repos));
    let serving = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, stub).await {
            panic!("the stub peer stopped: {e}");
        }
    });
    (port, serving)
}

fn descriptor(port: u16) -> peer::PeerDescriptor {
    peer::PeerDescriptor {
        daemon_id: "01PEERFAKE".into(),
        name: "wsl-box".into(),
        avatar: "🐺".into(),
        address: "127.0.0.1".into(),
        port,
        environment: "WSL: Ubuntu-22.04".into(),
        os: String::new(),
        token: "tok".into(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    }
}

/// The fleet body, read from `fleet_route` with `cache` as its memory.
async fn fleet(dir: &Path, cache: &PeerRepoCache) -> serde_json::Value {
    let resp = fleet_route(
        LocalRepos {
            registry_path: dir.join("repos.toml"),
            facts: repo_facts::new_flight(),
        },
        Arc::new(PeerJoin::new(dir.join("peers"))),
        ThisDaemon {
            identity: Some(identity::Identity {
                id: ulid::Ulid::nil(),
                name: "anvil".into(),
                avatar: "🐙".into(),
            }),
            environment: "Windows".into(),
        },
        Arc::clone(cache),
        1,
    )
    .await;
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).unwrap()
}

/// The slugs of the peer rows in a fleet body.
fn peer_slugs(body: &serde_json::Value) -> Vec<String> {
    body["repos"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["local"] == false)
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect()
}

/// A reachable peer that answers `/api/repos` with `mode` after one good
/// answer: the fleet keeps the good answer and the peer stays reachable.
async fn keeps_the_last_good_repos_when_the_peer_serves(mode: u8) {
    let dir = tempfile::tempdir().unwrap();
    let served = Arc::new(AtomicU8::new(GOOD));
    let (port, serving) = serve_peer(Arc::clone(&served)).await;
    peer::write_descriptor(dir.path(), &descriptor(port)).unwrap();
    let cache = PeerRepoCache::default();

    let first = fleet(dir.path(), &cache).await;
    assert_eq!(peer_slugs(&first), ["owner/theirs"], "got: {first}");

    served.store(mode, Ordering::SeqCst);
    let after = fleet(dir.path(), &cache).await;
    serving.abort();
    assert_eq!(after["peers"][0]["state"], "reachable", "got: {after}");
    assert_eq!(
        peer_slugs(&after),
        ["owner/theirs"],
        "the last good repo list stays, and nothing from this answer is read: {after}"
    );
}

/// The host that needs an update most is one that this daemon no longer connects to.
#[tokio::test]
async fn a_peer_on_an_older_protocol_gives_its_version_and_keeps_it_when_it_stops() {
    let older = serde_json::json!({ "version": "v0.0.1-rc.1" });
    gives_its_version(older, false).await;
    let newer = serde_json::json!({ "version": "v0.0.1-rc.1", "keeps_always_on": true });
    gives_its_version(newer, true).await;
}

async fn gives_its_version(about: serde_json::Value, keeps_always_on: bool) {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let hello = || async {
        Json(serde_json::json!({
            "protocol_version": peer::PEER_PROTOCOL_VERSION - 1,
            "environment": "macOS",
        }))
    };
    let about = move || std::future::ready(Json(about.clone()));
    let stub = Router::new()
        .route("/api/peer/hello", get(hello))
        .route("/api/about", get(about));
    let serving = tokio::spawn(async move { axum::serve(listener, stub).await });
    let host = peer::PeerDescriptor {
        os: fleet::THIS_OS.to_owned(),
        ..descriptor(port)
    };
    peer::write_descriptor(dir.path(), &host).unwrap();
    let cache = PeerRepoCache::default();

    let up = fleet(dir.path(), &cache).await["peers"][0].clone();
    serving.abort();
    assert_eq!(up["state"], "version-mismatch", "got: {up}");
    assert_eq!(up["version"], "v0.0.1-rc.1", "got: {up}");
    assert_eq!(up["keeps_always_on"], keeps_always_on, "got: {up}");
    assert!(up["update"].is_string(), "got: {up}");

    peer::write_descriptor(dir.path(), &descriptor(1)).unwrap();
    let down = fleet(dir.path(), &cache).await["peers"][0].clone();
    assert_eq!(
        down["version"], "v0.0.1-rc.1",
        "the last version stays: {down}"
    );
}

#[tokio::test]
async fn a_peer_that_refuses_its_repos_keeps_its_last_known_repos() {
    keeps_the_last_good_repos_when_the_peer_serves(REFUSED).await;
}

#[tokio::test]
async fn a_peer_that_serves_an_unreadable_repo_list_keeps_its_last_known_repos() {
    keeps_the_last_good_repos_when_the_peer_serves(UNREADABLE).await;
}

/// A probe task that fails leaves its peer listed, as unreachable, and the
/// peer still reaches the repo rows.
#[tokio::test]
async fn a_probe_task_that_fails_is_an_unreachable_row() {
    let mut set: tokio::task::JoinSet<(usize, Probed)> = tokio::task::JoinSet::new();
    set.spawn(async { (0, (peer::client::PeerStatus::Reachable, None, None)) });
    set.spawn(async { panic!("a probe task that fails") });
    let probed = collect_probes(set, 2).await;

    let mut lost = descriptor(2);
    lost.daemon_id = "01PEERLOST".into();
    let descriptors = [descriptor(1), lost];
    let recalled = [None, None];
    let fallback = probe_did_not_complete();
    let (views, input) = peer_rows(&descriptors, &probed, &recalled, &fallback);

    let states: Vec<(&str, &str)> = views
        .iter()
        .map(|v| (v.daemon_id.as_str(), v.state.as_str()))
        .collect();
    assert_eq!(
        states,
        [("01PEERFAKE", "reachable"), ("01PEERLOST", "unreachable")],
        "the peer whose probe failed is listed, not dropped"
    );
    assert!(
        views[1].diagnosis.contains("WSL: Ubuntu-22.04"),
        "the diagnosis names the environment: {}",
        views[1].diagnosis
    );
    assert_eq!(input.len(), 2, "both peers reach the repo rows");
}

/// With no local repo and no peer, the reply still names this daemon.
#[tokio::test]
async fn the_reply_names_this_daemon_with_no_local_repo() {
    let dir = tempfile::tempdir().unwrap();
    let body = fleet(dir.path(), &PeerRepoCache::default()).await;
    assert_eq!(body["repos"], serde_json::json!([]), "got: {body}");
    assert_eq!(
        body["this"],
        serde_json::json!({
            "daemon_id": ulid::Ulid::nil().to_string(),
            "daemon_name": "anvil",
            "environment": "Windows",
            "os": std::env::consts::OS,
        })
    );
}

/// The same silent peer, folded by the fleet and by usage.
#[tokio::test]
async fn an_unanswered_peer_has_one_shape_in_fleet_and_usage() {
    let d = descriptor(1);
    let cache = PeerRepoCache::default();
    let good = PeerAnswer::Answered {
        status: 200,
        body: br#"[{"id":"owner/theirs","path":"/home/p/x","reachable":true}]"#.to_vec(),
    };
    let reachable = peer::client::PeerStatus::Reachable;
    let before = vec![Some(settle(reachable, None, Some(&good), &d))];
    recall_repos(&cache, &mut [d.clone()], &before);

    let silent = Arc::new(PeerAnswer::Unanswered {
        reason: "timed out".into(),
    });
    let reachable = peer::client::PeerStatus::Reachable;
    let after = vec![Some(settle(reachable, None, Some(&silent), &d))];
    let descriptors = [d.clone()];
    let recalled = recall_repos(&cache, &mut [d.clone()], &after);
    let fallback = probe_did_not_complete();
    let (views, input) = peer_rows(&descriptors, &after, &recalled, &fallback);
    assert_eq!(views[0].state, "unreachable");
    assert_eq!(views[0].daemon_id, "01PEERFAKE");
    let rows = fleet::aggregate(
        ("", "", "Windows", &registry::RegistryStore::default()),
        &input,
    );
    assert_eq!(
        rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["owner/theirs"],
        "the last-known repos stay"
    );

    let local = crate::usage::UsageContribution {
        daemon_id: Some("local".into()),
        records: vec![],
        interactive: vec![],
    };
    let folded = crate::usage::fold_fleet_usage(local, [(d, silent)], []);
    assert_eq!(folded.missing.len(), 1);
    assert_eq!(folded.missing[0].daemon_id, "01PEERFAKE");
    assert_eq!(folded.missing[0].why, "timed out");
}

#[test]
fn a_peer_on_an_older_protocol_keeps_its_identity_and_asks_for_an_update() {
    let reject = peer::PeerReject::IncompatibleVersion {
        file: "01AAA.toml".to_owned(),
        daemon_id: "01AAA".to_owned(),
        environment: "WSL: Ubuntu".to_owned(),
        theirs: 1,
    };
    let view = reject_view(&reject);
    assert_eq!(view.daemon_id, "01AAA");
    assert_eq!(view.environment, "WSL: Ubuntu");
    assert_eq!(view.state, "version-mismatch");
    assert!(view.diagnosis.contains("Upgrade"), "{}", view.diagnosis);

    let bad = peer::PeerReject::Malformed {
        file: "x.toml".to_owned(),
        why: "no".to_owned(),
    };
    let view = reject_view(&bad);
    assert_eq!(view.daemon_id, "malformed:x.toml");
    assert_eq!(view.state, "malformed");
}

#[test]
fn a_host_whose_token_does_not_open_is_a_whole_row_with_the_reason() {
    let host = peer::PeerDescriptor {
        daemon_id: "01AAA".to_owned(),
        token: String::new(),
        tunnel: Some(peer::TunnelSpec {
            destination: "svrapp".to_owned(),
            peer_port: 7257,
            peer_socket: None,
            local_port: 7401,
            identity_file: None,
            uses_peer_key: false,
            local_name: None,
        }),
        ..descriptor(7401)
    };
    let reject = peer::PeerReject::ClosedToken {
        file: "01AAA.toml".to_owned(),
        host: Box::new(host.clone()),
        why: "It does not open.".to_owned(),
    };
    let view = reject_view(&reject);
    assert_eq!((view.daemon_id, view.name), (host.daemon_id, host.name));
    assert_eq!(view.destination.as_deref(), Some("svrapp"));
    assert!(view.tunnel);
    assert_eq!(view.state, "refused");
    assert_eq!(view.diagnosis, "It does not open.");
}
