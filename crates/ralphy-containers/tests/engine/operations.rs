//! The operations that change a container.

use std::time::{Duration, Instant};

use ralphy_containers::{ContainerOperation, Engine, EngineCause, EngineKind, Limits};
use serde_json::json;

use crate::{cause_of, Fake, PATIENCE};

const OPERATIONS: [(ContainerOperation, &str); 3] = [
    (ContainerOperation::Start, "start"),
    (ContainerOperation::Stop, "stop"),
    (ContainerOperation::Restart, "restart"),
];

/// A folder with the one container `a`, whose stop time is `stop`.
fn container_with(stop: Option<i64>) -> tempfile::TempDir {
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let inspected = json!({ "Config": { "StopTimeout": stop } }).to_string();
    let id = "a".repeat(64);
    let files = [
        (format!("containers_{id}_json.json"), inspected.as_str()),
        (
            "version.json".to_owned(),
            include_str!("../fixtures/docker/version.json"),
        ),
    ];
    for (name, text) in files {
        std::fs::write(fixtures.path().join(name), text).expect("a fixture is written");
    }
    fixtures
}

/// The requests of `operation` on the container `a`.
async fn asked(
    fake: &Fake,
    engine: &Engine,
    kind: EngineKind,
    operation: ContainerOperation,
) -> Vec<String> {
    let before = fake.requests().len();
    let done = engine.operate(kind, &"a".repeat(64), operation).await;
    assert_eq!(done, Ok(()), "{operation:?}");
    fake.requests().split_off(before)
}

#[tokio::test]
async fn start_stop_and_restart_reach_the_engine() {
    let id = "a".repeat(64);
    let rows = [
        (EngineKind::DockerLinux, Some(25), ""),
        (EngineKind::Podman, Some(25), "?t=25"),
        (EngineKind::Podman, None, "?t=10"),
        (EngineKind::Podman, Some(-1), "?t=0"),
    ];
    for (kind, stop, time) in rows {
        let fixtures = container_with(stop);
        let fake = Fake::serving(fixtures.path(), "1.44");
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        for (operation, word) in OPERATIONS {
            let mut wanted = vec![format!("GET /v1.44/containers/{id}/json")];
            let time = if word == "restart" { time } else { "" };
            wanted.push(format!("POST /v1.44/containers/{id}/{word}{time}"));
            if word == "start" {
                wanted.remove(0);
            }
            assert_eq!(asked(&fake, &engine, kind, operation).await, wanted);
        }
        let gone = "f".repeat(64);
        let gone = engine.operate(kind, &gone, ContainerOperation::Stop);
        let refused = Err(EngineCause::Refused { status: 404 });
        assert_eq!(cause_of(gone.await), refused);
    }

    // An engine answers 304 when the container already is so.
    for (operation, word) in [OPERATIONS[0], OPERATIONS[1]] {
        let already = format!("/containers/{id}/{word}=304");
        let fake = Fake::new("docker", "1.44").with("--status", &already);
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        asked(&fake, &engine, EngineKind::DockerLinux, operation).await;
    }
}

#[tokio::test]
async fn an_operation_has_the_stop_time_of_its_container() {
    let limits = Limits {
        operation: Duration::from_secs(600),
        after_stop: Duration::from_millis(500),
        longest_operation: Duration::from_secs(3),
        ..Limits::default()
    };
    // The last one counts the time in which the engine says the stop time.
    let rows = [
        (1, 0, 1_500..2_900),
        (600, 0, 3_000..20_000),
        (-1, 0, 3_000..20_000),
        (600, 2_000, 3_000..4_800),
    ];
    for (operation, word) in [OPERATIONS[1], OPERATIONS[2]] {
        for (stop, slow, wanted) in &rows {
            let fixtures = container_with(Some(*stop));
            let silent = format!("/containers/{}/{word}=1", "a".repeat(64));
            let slow = format!("/containers/{}/json={slow}", "a".repeat(64));
            let fake = Fake::serving(fixtures.path(), "1.44").with("--silent-at", &silent);
            let fake = fake.with("--delay", &slow);
            let engine = fake.connect(&limits).await.expect("it connects");
            let started = Instant::now();
            let id = "a".repeat(64);
            let done = engine.operate(EngineKind::DockerLinux, &id, operation);
            let done = tokio::time::timeout(PATIENCE, done).await;
            assert_eq!(done, Ok(Err(EngineCause::TimedOut.into())));
            let took = started.elapsed().as_millis();
            assert!(wanted.contains(&took), "{word} {stop}: {took} ms");
        }
    }
}

#[tokio::test]
async fn a_container_without_a_stop_time_has_that_of_its_engine() {
    let limits = Limits {
        after_stop: Duration::from_secs(2),
        ..Limits::default()
    };
    let id = "a".repeat(64);
    let rows = [
        (EngineKind::DockerLinux, 10),
        (EngineKind::WslContainers, 10),
        (EngineKind::DockerWindows, 30),
    ];
    for (kind, stop) in rows {
        for (operation, word) in [OPERATIONS[1], OPERATIONS[2]] {
            let fixtures = container_with(None);
            let silent = format!("/containers/{id}/{word}=1");
            let fake = Fake::serving(fixtures.path(), "1.44").with("--silent-at", &silent);
            let engine = fake.connect(&limits).await.expect("it connects");
            let done = engine.operate(kind, &id, operation);
            tokio::pin!(done);
            let asked = format!("POST /v1.44/containers/{id}/{word}");
            tokio::select! {
                early = &mut done => panic!("{kind:?} {word}: {early:?}"),
                () = fake.wait_for(&asked, 1) => {}
            }
            for (seconds, ended) in [(stop, false), (2, true)] {
                // Only the clock of the client: the engine is a real process.
                tokio::time::pause();
                tokio::time::advance(Duration::from_secs(seconds)).await;
                tokio::time::resume();
                let now = tokio::time::timeout(Duration::from_millis(300), &mut done).await;
                let wanted = ended.then_some(Err(EngineCause::TimedOut.into()));
                assert_eq!(now.ok(), wanted, "{kind:?} {word}: {seconds} s more");
            }
        }
    }
}

#[tokio::test]
async fn a_port_in_use_is_a_cause_of_its_own() {
    let docker = "driver failed: Bind for 0.0.0.0:8080 failed: port is already allocated";
    let bound = "failed to bind host port for 127.0.0.1:8080:172.17.0.3:80/tcp: \
        address already in use";
    let podman = "rootlessport listen tcp 127.0.0.1:59208: bind: address already in use";
    let windows = "listen tcp 0.0.0.0:8080: bind: Only one usage of each socket address \
        (protocol/network address/port) is normally permitted.";
    let refused = EngineCause::Refused { status: 500 };
    let rows = [
        (docker, EngineCause::PortInUse),
        (bound, EngineCause::PortInUse),
        (podman, EngineCause::PortInUse),
        (windows, EngineCause::PortInUse),
        ("Address already in use", refused.clone()),
        ("no such image", refused),
    ];
    let id = "a".repeat(64);
    for (words, wanted) in rows {
        let fake = Fake::new("docker", "1.44")
            .with("--status", &format!("/containers/{id}/start=500"))
            .with("--says", &json!({ "message": words }).to_string());
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let start = engine.operate(EngineKind::DockerLinux, &id, ContainerOperation::Start);
        let error = start.await.expect_err("the engine refuses");
        assert_eq!(error.cause(), &wanted, "{words}");
        assert_eq!(json!(error.text()), words);
    }
}
