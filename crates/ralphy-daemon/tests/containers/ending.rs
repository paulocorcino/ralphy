//! Operations on containers while the daemon stops.

use std::time::{Duration, Instant};

use ralphy_containers::{EngineKind, EngineSearch, Limits, Programs};
use ralphy_daemon::auth::AuthState;
use serde_json::{json, Value};

use crate::detail::database;
use crate::live::{wait_until, DOCKER};
use crate::lost::Lines;
use crate::operations::{target, VERBS};
use crate::{later, Daemon, Fake};

/// The daemon of an engine of WSL containers whose operations have a long time.
fn patient_daemon(engine: &Fake) -> Daemon {
    let limits = Limits {
        operation: Duration::from_secs(600),
        longest_operation: Duration::from_secs(600),
        ..Daemon::patient(&Limits::default())
    };
    let programs = Programs::default().with(EngineKind::WslContainers, engine.command());
    let search = EngineSearch::of([engine.place()], limits).with_programs(programs);
    Daemon::searching(search, AuthState::localhost())
}

#[tokio::test]
async fn a_daemon_that_stops_begins_no_operation() {
    let engine = Fake::new("docker", "1.44");
    let daemon = Daemon::of(&engine, AuthState::localhost());
    daemon.containers().await;
    daemon.stop.send_replace(true);
    let before = engine.log();
    for verb in VERBS {
        let (_, reply) = daemon.command(verb, target(), None).await;
        assert_eq!(
            reply["failure"]["code"], "containers-daemon-stops",
            "{reply}"
        );
    }
    assert_eq!(engine.log(), before, "no engine is asked");
}

#[test]
fn a_restart_still_running_5_s_after_the_stop_is_cut_and_logged() {
    Lines::of_every_thread(tracing::Level::WARN, cut_restart);
}

async fn cut_restart(lines: Lines) {
    let engine = Fake::new("docker", "1.44").with("--outlives", "60000");
    let daemon = patient_daemon(&engine);
    let start = format!("wslc start {}", database());
    let ends = async {
        wait_until("its start runs", || engine.count(&start) == 1).await;
        daemon.stop.send_replace(true);
        tokio::time::sleep(Duration::from_millis(100)).await;
        later(4).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(lines.text(), "", "it has 5 s");
        Instant::now()
    };
    let ((_, reply), ended) = tokio::join!(daemon.command(VERBS[2], target(), None), ends);
    assert!(
        ended.elapsed() < Duration::from_secs(3),
        "{:?}",
        ended.elapsed()
    );
    let failure = reply.pointer("/failure/code");
    assert_eq!(failure, Some(&json!("containers-engine-late")), "{reply}");
    let left_stopped = reply.pointer("/left_stopped");
    assert_eq!(
        left_stopped,
        Some(&json!(true)),
        "its stop was done: {reply}"
    );
    let text = lines.text();
    let cut: Vec<&str> = text.lines().filter(|line| line.contains("cut")).collect();
    assert_eq!(cut.len(), 1, "one line for the cut restart: {text}");
    for named in [DOCKER, &database(), "Restart"] {
        assert!(text.contains(named), "{named}: {text}");
    }
    // The program that starts the container is gone: it would write on for a minute.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let still = engine.count("still");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(engine.count("still"), still, "its program was ended");
}

/// Whether a page that shows the list is told to read `DOCKER` again.
async fn is_told(channel: &mut crate::page::Channel) -> bool {
    let frame = crate::live::next(channel, "containers.dirty", crate::live::PATIENCE).await;
    let wanted: Value = json!({ "daemon": crate::DAEMON_ID, "engine": DOCKER });
    frame == Some(wanted)
}

#[tokio::test]
async fn an_operation_marks_the_list_also_when_it_fails_or_its_page_went_away() {
    let engine = Fake::new("docker", "1.44")
        .with("--start-says", "The port is taken.")
        .with("--delay", &format!("/containers/{}/json=500", database()));
    let search = EngineSearch::of(
        [engine.place()],
        Limits {
            watch: crate::live::only_events(),
            ..Daemon::patient(&Limits::default())
        },
    );
    let programs = Programs::default().with(EngineKind::WslContainers, engine.command());
    let daemon = Daemon::searching(search.with_programs(programs), AuthState::localhost());
    let port = crate::live::listen(&daemon).await;
    let mut channel = crate::live::watched(&engine, port).await;

    let (_, reply) = daemon.command(VERBS[2], target(), None).await;
    assert_eq!(reply["left_stopped"], true, "{reply}");
    assert!(is_told(&mut channel).await, "the container is stopped now");

    let asked = format!("GET /v1.44/containers/{}/json", database());
    tokio::select! {
        (_, reply) = daemon.command(VERBS[2], target(), None) => panic!("too early: {reply}"),
        () = wait_until("the restart began", || engine.count(&asked) == 2) => {}
    }
    assert!(is_told(&mut channel).await, "no page waits for the reply");
}
