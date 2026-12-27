//! The Engine verbs: start, stop and restart a container.

use std::path::Path;

use axum::http::StatusCode;
use ralphy_daemon::auth::{AuthPolicy, AuthState};
use ralphy_daemon::epoch::SessionEpoch;
use serde_json::{json, Value};

use crate::detail::database;
use crate::live::{wait_until, DOCKER};
use crate::{Daemon, Fake, DAEMON_ID};

pub(crate) const VERBS: [&str; 3] = [
    "engine.container.start",
    "engine.container.stop",
    "engine.container.restart",
];

pub(crate) fn target() -> Value {
    json!({ "daemon": DAEMON_ID, "engine": DOCKER, "id": database() })
}

/// How many operations the engine got.
pub(crate) fn operations(engine: &Fake) -> usize {
    let log = engine.log();
    log.lines().filter(|line| line.starts_with("POST ")).count()
}

/// The `command` lines of the audit log.
pub(crate) fn audit_lines(daemon: &Daemon) -> Vec<Value> {
    lines_of(daemon, "command")
}

/// The lines of the audit log with the event `event`.
pub(crate) fn lines_of(daemon: &Daemon, event: &str) -> Vec<Value> {
    let log = std::fs::read_to_string(daemon.store.path().join("daemon-audit.jsonl"));
    let log = log.unwrap_or_default();
    let lines = log
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line is JSON"));
    lines
        .filter(|line: &Value| line["event"] == event)
        .collect()
}

#[tokio::test]
async fn an_operation_of_the_page_is_done() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::of(&engine, AuthState::localhost());
    for verb in VERBS {
        let (status, reply) = daemon.command(verb, target(), None).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        crate::golden::check(verb, reply, &[]);
    }
    let start = format!("wslc start {}", database());
    let stop = format!("POST /v1.44/containers/{}/stop", database());
    let log = engine.log();
    let done = log
        .lines()
        .filter(|line| [&start, &stop].contains(&&(*line).to_owned()));
    // The start, the stop, and the two parts of the restart.
    assert_eq!(done.collect::<Vec<_>>(), [&start, &stop, &stop, &start]);
}

#[tokio::test]
async fn a_restart_that_leaves_the_container_stopped_says_so() {
    let words = "The port 8080 is taken.\nError code: WSAEADDRINUSE";
    let engine = Fake::new("docker", "1.44").with("--start-says", words);
    let daemon = Daemon::of(&engine, AuthState::localhost());
    let (_, reply) = daemon.command(VERBS[2], target(), None).await;
    crate::golden::check("engine.container.restart--left-stopped", reply, &[]);
    let (_, reply) = daemon.command(VERBS[0], target(), None).await;
    assert_eq!(reply["failure"]["code"], "containers-port-in-use");
    assert_eq!(reply.get("left_stopped"), None, "a start stops nothing");
}

#[tokio::test]
async fn a_restart_that_would_lose_the_container_is_refused() {
    let id = database();
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ralphy-containers/tests/fixtures");
    for file in std::fs::read_dir(from.join("docker")).expect("the fixtures are there") {
        let file = file.expect("a fixture reads");
        let copied = std::fs::copy(file.path(), fixtures.path().join(file.file_name()));
        copied.expect("a fixture is copied");
    }
    let removed = json!({ "Id": id, "HostConfig": { "AutoRemove": true } }).to_string();
    let inspected = fixtures.path().join(format!("containers_{id}_json.json"));
    std::fs::write(inspected, removed).expect("a fixture is written");
    let fixtures = fixtures.path().to_str().expect("a temp path is text");
    let engine = Fake::new("docker", "1.44").with("--fixtures", fixtures);
    let daemon = Daemon::of(&engine, AuthState::localhost());
    let (_, reply) = daemon.command(VERBS[2], target(), None).await;
    assert_eq!(
        reply["failure"]["code"], "containers-removed-at-stop",
        "{reply}"
    );
    assert_eq!(operations(&engine), 0, "it is not stopped");
}

#[tokio::test]
async fn a_restart_goes_on_when_the_page_goes_away() {
    let engine = Fake::new("docker", "1.44");
    let slow = format!("/containers/{}/json=1000", database());
    let engine = engine.with("--delay", &slow);
    let daemon = Daemon::of(&engine, AuthState::localhost());
    let asked = format!("GET /v1.44/containers/{}/json", database());
    tokio::select! {
        (_, reply) = daemon.command(VERBS[2], target(), None) => panic!("too early: {reply}"),
        () = wait_until("the restart began", || engine.count(&asked) == 1) => {}
    }
    let start = format!("wslc start {}", database());
    assert_eq!(engine.count(&start), 0);
    wait_until("the container started again", || engine.count(&start) == 1).await;
}

#[tokio::test]
async fn a_malformed_target_never_reaches_the_engine() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    let id = database();
    let malformed = [
        json!({}),
        json!({ "engine": DOCKER }),
        json!({ "engine": DOCKER, "id": "shop-db-1" }),
        json!({ "engine": DOCKER, "id": format!("{id}/../../info") }),
        json!({ "engine": DOCKER, "id": [id] }),
        json!({ "engine": "../x", "id": id }),
        json!({ "id": id }),
        json!({ "daemon": 7, "engine": DOCKER, "id": id }),
        json!({ "daemon": "another", "engine": DOCKER, "id": id }),
    ];
    for verb in VERBS {
        for payload in &malformed {
            let (_, reply) = daemon.command(verb, payload.clone(), None).await;
            let code = &reply["failure"]["code"];
            assert_eq!(code, "containers-bad-target", "{verb} {payload}");
        }
    }
    assert_eq!(engine.log(), "", "no engine is asked");
    let lines = audit_lines(&daemon);
    assert!(
        lines.iter().all(|line| line.get("target").is_none()),
        "{lines:?}"
    );

    let (_, reply) = daemon.command(VERBS[1], target(), None).await;
    assert_eq!(reply["status"], "ok", "a good target reaches it: {reply}");
}

#[tokio::test]
async fn a_bearer_is_refused_every_engine_verb() {
    let engine = Fake::new("docker", "1.44");
    let token = "peer-token";
    let policy = AuthPolicy::Bearer(token.to_owned());
    let auth = AuthState::fixed(policy, SessionEpoch::in_memory_detached());
    let daemon = Daemon::new([engine.place()], auth);
    for verb in VERBS {
        let (status, reply) = daemon.command(verb, target(), Some(token)).await;
        assert_eq!(status, StatusCode::OK, "the token is good: {reply}");
        let code = &reply["failure"]["code"];
        assert_eq!(code, "containers-operator-only", "{verb}");
        let peer = daemon.post("/api/peer/command", verb, target(), Some(token));
        let (_, reply) = peer.await;
        assert_eq!(reply["status"], "error", "{verb}: {reply}");
    }
    assert_eq!(engine.log(), "", "no engine is asked");

    let own = Daemon::of(&engine, AuthState::localhost());
    for verb in VERBS {
        let (_, reply) = own.command(verb, target(), None).await;
        assert_eq!(reply["status"], "ok", "an operator is not refused: {verb}");
    }
}

#[tokio::test]
async fn an_engine_operation_writes_one_audit_line() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::new([engine.place()], AuthState::localhost());
    daemon.command(VERBS[0], target(), None).await;
    daemon.containers().await;
    daemon.command(VERBS[1], target(), None).await;

    let lines = audit_lines(&daemon);
    let [unlisted, listed] = lines.as_slice() else {
        panic!("one line for each operation: {lines:?}");
    };
    assert_eq!(unlisted["target"], json!(database()), "it has no name yet");
    assert_eq!(listed["verb"], VERBS[1]);
    assert_eq!(listed["engine"], DOCKER);
    assert_eq!(listed["target"], "shop-db-1");
}

#[tokio::test]
async fn an_operation_that_is_not_done_says_why() {
    let refused = format!("/containers/{}/stop=409", database());
    let refusing = Fake::new("docker", "1.44").with("--status", &refused);
    let docker = Fake::new("docker", "1.44");
    let with = |name: &str, value: &str| {
        let mut target = target();
        target[name] = json!(value);
        target
    };
    let rows = [
        (
            &docker,
            with("id", &"f".repeat(64)),
            "containers-no-container",
        ),
        (&docker, with("engine", "another"), "containers-no-engine"),
        (&refusing, target(), "containers-engine-refused"),
    ];
    for (fake, target, wanted) in rows {
        let daemon = Daemon::new([fake.place()], AuthState::localhost());
        let (_, reply) = daemon.command(VERBS[1], target, None).await;
        assert_eq!(reply["failure"]["code"], wanted, "{reply}");
    }

    let daemon = Daemon::new([docker.place()], AuthState::localhost());
    let before = docker.log();
    daemon.switch(false).await;
    let (_, reply) = daemon.command(VERBS[1], target(), None).await;
    assert_eq!(reply["failure"]["code"], "containers-off", "{reply}");
    assert_eq!(docker.log(), before, "a view that is off asks no engine");
}

#[test]
fn an_operation_ends_before_the_page_stops_waiting() {
    let longest = ralphy_containers::Limits::default().longest_operation;
    assert!(longest < ralphy_daemon::dispatch::REPLY_DEADLINE);
}
