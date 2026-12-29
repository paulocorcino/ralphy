//! What the route answers, and when it asks an engine.

use ralphy_containers::{EngineKind, EngineSearch, Limits, Place, Programs, TunnelCommand};
use ralphy_daemon::auth::AuthState;
use serde_json::{json, Value};

use crate::lost::Outage;
use crate::{Daemon, Fake, DAEMON_ID};

#[tokio::test]
async fn a_search_is_reused_for_60_seconds() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    // One search asks `/info` once, and each read asks for the list.
    let asked = || (engine.asked("/info"), engine.asked("/containers/json"));
    assert_eq!(engine.log(), "", "a daemon that starts asks nothing");

    tokio::join!(daemon.containers(), daemon.containers());
    assert_eq!(asked(), (1, 2), "two reads at once share the search");

    for (later, searches, reads) in [(45, 1, 3), (20, 2, 4)] {
        crate::later(later).await;
        daemon.containers().await;
        assert_eq!(asked(), (searches, reads), "{later} s later");
    }
}

#[tokio::test]
async fn a_failure_that_can_pass_is_kept_for_5_seconds() {
    let not_reachable = json!(["not-reachable", "refused"]);
    let rows = [
        ("busy", 5, not_reachable),
        ("stopped", 60, json!(["stopped", null])),
    ];
    for (state, kept, failed) in rows {
        let outage = Outage::new();
        let engine = outage.of(Fake::new("docker", "1.44"));
        let daemon = Daemon::new([engine.place()], AuthState::localhost());
        let read = async || {
            let reply = daemon.containers().await;
            let engine = reply["daemons"][0]["engines"][0].clone();
            json!([engine["state"], engine["reason"]])
        };
        outage.is(state);
        assert_eq!(read().await, failed);
        outage.is("");
        crate::later(kept - 2).await;
        assert_eq!(read().await, failed, "{state}: the search is not old yet");
        crate::later(3).await;
        assert_eq!(read().await, json!(["ready", null]), "{state}");
    }
}

#[tokio::test]
async fn a_search_is_kept_longer_while_its_engine_fails_again() {
    let (outage, other_outage) = (Outage::new(), Outage::new());
    let engine = outage.of(Fake::new("docker", "1.44"));
    let other = other_outage.of(Fake::new("docker", "1.44"));
    let places = [engine.place(), other.place()];
    let daemon = Daemon::new(places, AuthState::localhost());
    let searches = || engine.asked("/version");
    // Each read but the first finds the last search kept, and then old.
    let kept_for = async |times: &[u64]| {
        for time in times {
            let before = searches();
            crate::later(time - 2).await;
            daemon.containers().await;
            assert_eq!(searches(), before, "{times:?}: before {time} s");
            crate::later(2).await;
            daemon.containers().await;
            assert!(searches() > before, "{times:?}: after {time} s");
        }
    };
    outage.is("busy");
    daemon.containers().await;
    kept_for(&[5, 10, 20, 40, 60, 60]).await;

    daemon.get("/api/containers?local=1&fresh=1", None).await;
    kept_for(&[5, 10]).await;

    // The engine answers, and another one fails in the same way.
    outage.is("");
    other_outage.is("busy");
    kept_for(&[20, 5, 10]).await;
}

#[tokio::test]
async fn the_local_route_answers_engines_and_containers() {
    let docker = Fake::new("docker", "1.44");
    let podman = Fake::new("podman", "1.40");
    let stopped = Fake::new("docker", "1.44").with("--status", "/version=500");
    let places = [
        docker.place(),
        podman.place(),
        stopped.place(),
        Place::named("tcp://10.0.0.7:2375"),
    ];
    let search = EngineSearch::of(places, Daemon::patient(&Limits::default()));
    let podman = TunnelCommand::new("podman", [""; 0]);
    let programs = Programs::default().with(EngineKind::Podman, podman);
    let daemon = Daemon::searching(search.with_programs(programs), AuthState::localhost());
    let (_, mut reply) = daemon.get("/api/containers?local=1", None).await;
    assert!(!reply.to_string().contains("forbidden"), "{reply}");
    // The shared file has the value of Windows and Linux.
    let engines = reply.pointer_mut("/daemons/0/engines");
    let engines = engines.and_then(Value::as_array_mut).expect("the engines");
    for engine in engines.iter_mut().filter(|e| e["kind"] == "docker-linux") {
        assert_eq!(engine["experimental"], cfg!(target_os = "macos"));
        engine["experimental"] = json!(false);
    }
    crate::golden::check("api-containers", reply, &[]);
}

#[tokio::test]
async fn a_daemon_with_the_view_off_reads_nothing() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    daemon.switch(false).await;
    let off = json!({ "daemons": [{ "daemon": DAEMON_ID, "state": "off", "engines": [] }] });
    assert_eq!(daemon.containers().await, off);
    assert_eq!(engine.log(), "", "no engine was called");

    daemon.switch(true).await;
    let on = daemon.containers().await;
    assert_eq!(on["daemons"][0]["state"], "on", "{on}");
    assert_eq!(engine.asked("/containers/json"), 1);

    daemon.switch(false).await;
    assert_eq!(daemon.containers().await, off);
    assert_eq!(
        engine.asked("/containers/json"),
        1,
        "the found engine rests"
    );
}

#[tokio::test]
async fn a_fresh_read_searches_again() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    let asked = || (engine.asked("/info"), engine.asked("/containers/json"));
    let fresh = || daemon.get("/api/containers?local=1&fresh=1", None);
    daemon.containers().await;
    assert_eq!(asked(), (1, 1));

    tokio::join!(fresh(), fresh());
    assert_eq!(asked(), (2, 3), "two fresh reads at once share one search");
    daemon.containers().await;
    assert_eq!(asked(), (2, 4), "a plain read uses the new search");

    daemon.switch(false).await;
    let (_, reply) = fresh().await;
    assert_eq!(reply["daemons"][0]["state"], "off", "{reply}");
    assert_eq!(asked(), (2, 4), "a view that is off calls no engine");
}

#[tokio::test]
async fn a_read_of_the_state_alone_asks_no_engine() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    let state = || daemon.get("/api/containers?local=1&only=state", None);
    let row =
        |state| json!({ "daemons": [{ "daemon": DAEMON_ID, "state": state, "engines": [] }] });
    assert_eq!(state().await.1, row("on"));
    assert_eq!(engine.log(), "", "no search and no engine call");

    daemon.switch(false).await;
    assert_eq!(state().await.1, row("off"));
}
