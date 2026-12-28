//! The operations that change a container.

use std::time::{Duration, Instant};

use ralphy_containers::{ContainerOperation, Engine, EngineCause, EngineKind, Limits, TunnelEnd};
use serde_json::{json, Value};

use crate::{cause_of, Fake, PATIENCE};

pub(crate) const WSL: EngineKind = EngineKind::WslContainers;

pub(crate) const OPERATIONS: [(ContainerOperation, &str); 3] = [
    (ContainerOperation::Start, "start"),
    (ContainerOperation::Stop, "stop"),
    (ContainerOperation::Restart, "restart"),
];

/// No operation here is asked by a process that ends.
pub(crate) fn goes_on() -> bool {
    false
}

/// A folder with the one container `a`, whose stop time is `stop`.
fn container_with(stop: Option<i64>) -> tempfile::TempDir {
    container_that(stop, Some(false))
}

/// The same one, which its engine removes when it stops, or not.
pub(crate) fn container_that(stop: Option<i64>, removed: Option<bool>) -> tempfile::TempDir {
    inspected_as(&json!({
        "Config": { "StopTimeout": stop, "Labels": label(0) },
        "HostConfig": { "AutoRemove": removed },
    }))
}

/// What `wslc` writes on a container that has these `flags`.
pub(crate) fn label(flags: u64) -> Value {
    let label = json!({ "V1": { "Flags": flags, "Ports": [] } });
    json!({ "com.microsoft.wsl.container.metadata": label.to_string() })
}

/// A folder with the one container `a`, whose inspect answer is `inspected`.
pub(crate) fn inspected_as(inspected: &Value) -> tempfile::TempDir {
    let fixtures = tempfile::tempdir().expect("this test needs a temp dir");
    let inspected = inspected.to_string();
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
    let calls = || {
        let mut lines = fake.log();
        lines.retain(|line| line.contains(" /") || line.starts_with("wslc "));
        lines
    };
    let before = calls().len();
    let (program, id) = (fake.command(), "a".repeat(64));
    let done = engine.operate((kind, Some(&program)), &id, operation, &goes_on);
    assert_eq!(done.await, Ok(()), "{operation:?}");
    calls().split_off(before)
}

#[tokio::test]
async fn start_stop_and_restart_reach_the_engine() {
    let id = "a".repeat(64);
    let read = format!("GET /v1.44/containers/{id}/json");
    let post = |word: &str| format!("POST /v1.44/containers/{id}/{word}");
    let program = format!("wslc start {id}");
    // The service of Windows must know of each start of a WSL container, and a restart of
    // Podman takes a port before it is free.
    let rows = [
        (
            EngineKind::DockerLinux,
            post("start"),
            vec![post("restart")],
        ),
        (
            EngineKind::DockerWindows,
            post("start"),
            vec![post("restart")],
        ),
        (
            EngineKind::Podman,
            post("start"),
            vec![post("stop"), post("start")],
        ),
        (
            EngineKind::WslContainers,
            program.clone(),
            vec![post("stop"), program],
        ),
    ];
    for (kind, start, restart) in rows {
        let fixtures = container_with(Some(25));
        let fake = Fake::serving(fixtures.path(), "1.44");
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let wanted = [
            vec![start],
            vec![read.clone(), post("stop")],
            [vec![read.clone()], restart].concat(),
        ];
        for ((operation, _), wanted) in OPERATIONS.into_iter().zip(wanted) {
            assert_eq!(
                asked(&fake, &engine, kind, operation).await,
                wanted,
                "{kind:?}"
            );
        }
        let gone = "f".repeat(64);
        let gone = engine.operate((kind, None), &gone, ContainerOperation::Stop, &goes_on);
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
            let done = engine.operate((EngineKind::DockerLinux, None), &id, operation, &goes_on);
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
            // A restart of a WSL container begins with a stop.
            let is_wsl = kind == EngineKind::WslContainers;
            let word = if is_wsl { "stop" } else { word };
            let fixtures = container_with(None);
            let silent = format!("/containers/{id}/{word}=1");
            let fake = Fake::serving(fixtures.path(), "1.44").with("--silent-at", &silent);
            let engine = fake.connect(&limits).await.expect("it connects");
            let done = engine.operate((kind, None), &id, operation, &goes_on);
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
        let start = engine.operate(
            (EngineKind::DockerLinux, None),
            &id,
            ContainerOperation::Start,
            &goes_on,
        );
        let error = start.await.expect_err("the engine refuses");
        assert_eq!(error.cause(), &wanted, "{words}");
        assert_eq!(json!(error.text()), words);
    }
}

/// A port in use, in the form of `wslc` 3.0.5 on a Windows in German.
const WSLC_PORT: &str = "Port '127.0.0.1:8080/tcp' wird bereits verwendet.\n\
    Fehlercode: WSAEADDRINUSE\nSiehe https://github.com/microsoft/WSL/issues.";

#[tokio::test]
async fn a_start_that_wslc_refuses_is_read_by_its_code() {
    let id = "a".repeat(64);
    let failed = |code: &str| EngineCause::ProgramFailed(TunnelEnd::Code(code.to_owned()));
    let rows = [
        (WSLC_PORT, EngineCause::PortInUse),
        (
            "Container nicht gefunden.\nFehlercode: WSLC_E_CONTAINER_NOT_FOUND",
            EngineCause::Refused { status: 404 },
        ),
        (
            "exec: no such file\nFehlercode: E_INVALIDARG",
            failed("E_INVALIDARG"),
        ),
        // The words of another engine are no code.
        (
            "bind: address already in use",
            EngineCause::ProgramFailed(TunnelEnd::Exit(1)),
        ),
    ];
    for (words, wanted) in rows {
        let fake = Fake::new("docker", "1.44").with("--start-says", words);
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let program = fake.command();
        for (operation, stopped) in [
            (ContainerOperation::Start, false),
            (ContainerOperation::Restart, true),
        ] {
            let done = engine.operate((WSL, Some(&program)), &id, operation, &goes_on);
            let error = done.await.expect_err("wslc refuses");
            assert_eq!(error.cause(), &wanted, "{words}");
            assert_eq!(json!(error.text()), words);
            assert_eq!(error.is_left_stopped(), stopped, "{operation:?}");
            // Only the port of Podman comes free later.
            let starts = usize::from(stopped) + 1;
            assert_eq!(fake.count(&format!("wslc start {id}")), starts, "{words}");
            assert!(
                !format!("{error} {error:?}").contains("Fehler"),
                "{error:?}"
            );
        }
    }
}

#[tokio::test]
async fn wslc_gets_a_whole_id_and_no_more_time_than_a_start_has() {
    let limits = Limits {
        operation: Duration::from_millis(1_500),
        ..Limits::default()
    };
    let fake = Fake::new("docker", "1.44").with("--outlives", "20000");
    let engine = fake.connect(&limits).await.expect("it connects");
    let program = fake.command();
    let start = async |id: &str| {
        let start = ContainerOperation::Start;
        let done = engine.operate((WSL, Some(&program)), id, start, &goes_on);
        cause_of(done.await)
    };
    let short = "a".repeat(63);
    for id in ["shop-db-1", "--attach", &short, &"A".repeat(64)] {
        assert_eq!(
            start(id).await,
            Err(EngineCause::Refused { status: 404 }),
            "{id}"
        );
    }
    assert!(!fake.log().iter().any(|line| line.starts_with("wslc ")));

    let id = "a".repeat(64);
    assert_eq!(start(&id).await, Err(EngineCause::TimedOut));
    assert_eq!(fake.count(&format!("wslc start {id}")), 1);
    let still = fake.count("still");
    assert!(still > 0, "it ran until its limit");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fake.count("still"), still, "its program was ended");
}

#[tokio::test]
async fn a_restart_of_podman_waits_for_its_port() {
    let id = "a".repeat(64);
    let start = format!("POST /v1.44/containers/{id}/start");
    for (busy, wanted) in [(3, Ok(())), (4, Err(EngineCause::PortInUse))] {
        let fake = Fake::new("docker", "1.44")
            .with("--port-busy", &format!("/containers/{id}/start={busy}"));
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let began = Instant::now();
        let done = engine.operate(
            (EngineKind::Podman, None),
            &id,
            ContainerOperation::Restart,
            &goes_on,
        );
        let done = done.await;
        assert_eq!(
            done.is_err_and(|error| error.is_left_stopped()),
            wanted.is_err()
        );
        assert!(
            began.elapsed() >= Duration::from_millis(1_500),
            "three waits"
        );
        assert_eq!(fake.count(&start), 4, "{:?}", fake.log());
        let once = engine.operate(
            (EngineKind::Podman, None),
            &id,
            ContainerOperation::Start,
            &goes_on,
        );
        assert_eq!(cause_of(once.await), Ok(()), "a port that is free now");
    }
}
