//! WSL containers: the engine that answers after the search, and the end of the
//! tunnels of a dead daemon.

use std::time::Duration;

use ralphy_containers::{EngineSearch, Limits, TunnelMarker, WslContainers};
use ralphy_daemon::auth::AuthState;
use serde_json::json;

use crate::live::{list_channel, listen, next, wait_until, DOCKER, PATIENCE};
use crate::{Daemon, Fake};

/// A daemon whose only engine is the `wslc` of `fake`.
fn daemon(fake: &Fake, limits: &Limits) -> Daemon {
    let wsl = WslContainers::new(fake.command(), TunnelMarker::new("now"));
    let search = EngineSearch::of([], *limits).with_wsl_containers(wsl);
    Daemon::searching(search, AuthState::localhost())
}

#[tokio::test]
async fn a_slow_tunnel_reaches_the_page_with_no_second_open() {
    let engine = Fake::new("docker", "1.44").with("--delay", "/version=3000");
    let limits = Limits {
        search: Duration::from_secs(1),
        tunnel_health: Duration::from_secs(30),
        ..Limits::default()
    };
    let daemon = daemon(&engine, &limits);
    let port = listen(&daemon).await;
    let mut channel = list_channel(port).await;
    let first = daemon.containers().await;
    assert_eq!(first["daemons"][0]["engines"], json!([]), "no false state");

    let dirty = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert_eq!(dirty.expect("the page is told")["engine"], DOCKER);
    let then = daemon.containers().await;
    let engine = &then["daemons"][0]["engines"][0];
    assert_eq!(engine["kind"], "wsl-containers");
    assert_eq!(engine["state"], "ready");
    assert_eq!(engine["containers"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
async fn the_first_view_ends_the_old_tunnels_once() {
    let folder = tempfile::tempdir().expect("this test needs a temp dir");
    let session = folder.path().join("session");
    std::fs::write(&session, "11 old\n12 now\n").expect("the file is written");
    let session = session.to_str().expect("a temp path is text");
    let engine = Fake::new("docker", "1.44").with("--session", session);
    let limits = Limits {
        search: Duration::from_secs(30),
        tunnel_health: Duration::from_secs(30),
        ..Limits::default()
    };
    let daemon = daemon(&engine, &limits);
    assert_eq!(engine.log(), "", "a daemon that starts runs nothing");

    daemon.containers().await;
    wait_until("the old tunnel is ended", || engine.count("kill 11") == 1).await;
    daemon.get("/api/containers?local=1&fresh=1", None).await;
    // A second sweep would start with the search, before this read ends.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(engine.count("listed"), 1);
}
