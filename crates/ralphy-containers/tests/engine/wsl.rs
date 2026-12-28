//! WSL containers, whose `wslc` is the fake: its health, its failures, its
//! streams and the end of old tunnels.

use std::time::Duration;

use futures_util::StreamExt as _;
use ralphy_containers::{
    EngineAnswer, EngineCause, EngineKind, EngineReason, EngineSearch, EngineState, Limits,
    TunnelMarker, WslContainers,
};
use serde_json::json;

use crate::{cause_of, Fake, PATIENCE};

const GERMAN: &str = "Sitzung nicht gefunden: 'x'\r\n\
    Fehlercode: WSLC_E_SESSION_NOT_FOUND\r\n\
    Siehe https://github.com/microsoft/WSL/issues.";
const ENGLISH: &str = "The file is in use.\r\nError code: ERROR_SHARING_VIOLATION\r\n";
const NO_CODE: &str = "Cannot connect to the Docker daemon. ERROR in the engine";

fn search(fake: &Fake, limits: &Limits) -> EngineSearch {
    let wsl = WslContainers::new(fake.command(), TunnelMarker::new("now"));
    EngineSearch::of([], *limits).with_wsl_containers(wsl)
}

/// The one engine of a search that waits for it.
async fn answer(fake: &Fake, health: Duration) -> EngineAnswer {
    let limits = Limits {
        search: PATIENCE,
        tunnel_health: health,
        ..Limits::default()
    };
    let found = search(fake, &limits).run().await.expect("no settings here");
    assert_eq!(found.engines.len(), 1, "{found:?}");
    let engine = found.engines.first().expect("one engine");
    engine.read().await
}

#[tokio::test]
async fn an_unhealthy_tunnel_is_engine_api_not_reachable() {
    let silent = Fake::new("docker", "1.44").with("--delay", "/_ping=600000");
    let engine = answer(&silent, Duration::from_secs(5)).await;
    assert_eq!(engine.kind, EngineKind::WslContainers);
    assert_eq!(engine.state, EngineState::NotReachable);
    assert_eq!(engine.reason, Some(EngineReason::TimedOut));
}

#[tokio::test]
async fn wsl_containers_say_the_version_of_wslc() {
    let rows = [("wslc 3.0.5.0", Some("3.0.5.0")), ("no number", None)];
    for (printed, version) in rows {
        let fake = Fake::new("docker", "1.44").with("--program-version", printed);
        let engine = answer(&fake, PATIENCE).await;
        assert_eq!(engine.state, EngineState::Ready);
        assert_eq!(engine.program_version.as_deref(), version, "{printed}");
    }
}

#[tokio::test]
async fn a_wslc_failure_is_read_by_its_code() {
    let rows = [
        (GERMAN, "WSLC_E_SESSION_NOT_FOUND"),
        (ENGLISH, "ERROR_SHARING_VIOLATION"),
        ("Fehlercode: E_FAIL", "E_FAIL"),
        (NO_CODE, "exit code 1"),
    ];
    for (text, code) in rows {
        let failing = Fake::new("docker", "1.44").with("--ends-with", text);
        let engine = answer(&failing, PATIENCE).await;
        let said = (engine.state, engine.reason, engine.code.as_deref());
        let wanted = Some(EngineReason::NoConnection);
        assert_eq!(said, (EngineState::NotReachable, wanted, Some(code)));
        assert!(!format!("{engine:?}").contains(text), "no text in a log");
        let shown = text.replace('\r', "");
        assert_eq!(json!(engine.engine_text), shown.trim(), "{code}");
    }
}

#[tokio::test]
async fn the_sweep_ends_the_tunnels_of_another_daemon_only() {
    let folder = tempfile::tempdir().expect("this test needs a temp dir");
    let session = folder.path().join("session");
    let path = session.to_str().expect("a temp path is text");
    let rows = [
        (
            "11 old\n12 now\n13 older\n",
            2,
            &["listed", "kill 11,13"][..],
        ),
        ("12 now\n", 0, &["listed"]),
    ];
    for (tunnels, ended, log) in rows {
        std::fs::write(&session, tunnels).expect("the file is written");
        let fake = Fake::new("docker", "1.44").with("--session", path);
        let swept = search(&fake, &Limits::default()).end_old_tunnels().await;
        assert_eq!(swept.expect("the fake has a session"), ended);
        assert_eq!(fake.log(), log);
    }
}

#[tokio::test]
async fn a_sweep_fails_only_when_a_process_stays() {
    let folder = tempfile::tempdir().expect("this test needs a temp dir");
    let session = folder.path().join("session");
    let path = session.to_str().expect("a temp path is text");
    for (gone, swept) in [("11,13", true), ("11", false)] {
        std::fs::write(&session, "11 old\n12 now\n13 older\n").expect("the file is written");
        let fake = Fake::new("docker", "1.44")
            .with("--session", path)
            .with("--kill-fails", gone);
        let ended = search(&fake, &Limits::default()).end_old_tunnels().await;
        assert_eq!(ended.is_ok(), swept, "{gone} ended before the kill");
        assert_eq!(fake.log(), ["listed", "kill 11,13", "listed"]);
    }
}

#[tokio::test]
async fn a_dead_stream_ends_with_an_error() {
    let fake = Fake::new("docker", "1.44");
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let read = async {
        let (mut one, mut two) = (engine.changes(), engine.changes());
        let said = async {
            fake.wait_for("streaming", 2).await;
            engine
                .containers(EngineKind::DockerLinux)
                .await
                .expect("a tunnel beside the streams");
            assert_eq!(fake.count("open"), 3, "each stream holds a tunnel");
            fake.say(&[
                r#"{"Type":"container","Action":"start","Actor":{"ID":"c1"}}"#,
                "fail Error code: ERROR_SHARING_VIOLATION",
            ]);
        };
        let first = async {
            let mut next = async || one.next().await.map(cause_of);
            [next().await, next().await, next().await]
        };
        tokio::join!(first, two.next(), said).0
    };
    let heard = tokio::time::timeout(PATIENCE, read).await;
    let died = Some(Err(EngineCause::NotReachable));
    assert_eq!(heard, Ok([Some(Ok(())), died, None]));

    engine
        .containers(EngineKind::DockerLinux)
        .await
        .expect("the other tunnel still answers");
}
