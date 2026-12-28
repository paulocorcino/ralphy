//! A restart that is a stop and then a start: what it never loses, and its times.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ralphy_containers::{ContainerOperation, EngineCause, EngineKind, Limits};
use serde_json::{json, Value};

use crate::operations::{container_that, goes_on, inspected_as, label, OPERATIONS, WSL};
use crate::{cause_of, Fake, PATIENCE};

/// What the engine or its program was asked that changes the container `a`.
fn changes(fake: &Fake) -> Vec<String> {
    let mut lines = fake.log();
    lines.retain(|line| line.starts_with("POST ") || line.starts_with("wslc "));
    let (post, wslc) = (
        format!("POST /v1.44/containers/{}/", "a".repeat(64)),
        format!("wslc start {}", "a".repeat(64)),
    );
    let word = |line: &String| line.replace(&post, "").replace(&wslc, "wslc start");
    lines.iter().map(word).collect()
}

#[tokio::test]
async fn a_restart_never_stops_a_container_that_would_then_be_gone() {
    let id = "a".repeat(64);
    let unread = format!("/containers/{id}/json=503");
    let refused = EngineCause::Refused { status: 503 };
    let rows = [
        (Some(true), None, EngineCause::RemovedAtStop),
        (None, None, EngineCause::RemovalUnknown),
        (Some(false), Some(&unread), refused),
    ];
    for kind in [EngineKind::Podman, WSL] {
        for (removed, unread, wanted) in &rows {
            let fixtures = container_that(None, *removed);
            let mut fake = Fake::serving(fixtures.path(), "1.44");
            if let Some(unread) = unread {
                fake = fake.with("--status", unread);
            }
            let engine = fake.connect(&Limits::default()).await.expect("it connects");
            let program = fake.command();
            let on = (kind, Some(&program));
            let done = engine.operate(on, &id, ContainerOperation::Restart, &goes_on);
            let error = done.await.expect_err("it is refused");
            assert_eq!(error.cause(), wanted, "{kind:?}");
            assert!(!error.is_left_stopped());
            assert_eq!(changes(&fake), [""; 0], "{kind:?} {removed:?}");
            if unread.is_none() {
                let stop = engine.operate(on, &id, ContainerOperation::Stop, &goes_on);
                assert_eq!(
                    cause_of(stop.await),
                    Ok(()),
                    "a stop does what the engine does"
                );
                assert_eq!(changes(&fake), ["stop"]);
            }
        }
    }

    // Docker keeps such a container in its own restart (measured, 28.1.1).
    let fixtures = container_that(None, Some(true));
    let fake = Fake::serving(fixtures.path(), "1.44");
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let on = (EngineKind::DockerLinux, None);
    let done = engine.operate(on, &id, ContainerOperation::Restart, &goes_on);
    assert_eq!(cause_of(done.await), Ok(()));
    assert_eq!(changes(&fake), ["restart"]);
}

#[tokio::test]
async fn the_label_of_a_wsl_container_says_whether_a_stop_removes_it() {
    let id = "a".repeat(64);
    // The engine inside says `false` for each one: the service of Windows removes it.
    let rows: [(Value, Option<EngineCause>); 5] = [
        (label(0), None),
        (label(2), None),
        (label(1), Some(EngineCause::RemovedAtStop)),
        (label(3), Some(EngineCause::RemovedAtStop)),
        (json!({}), Some(EngineCause::RemovalUnknown)),
    ];
    for (labels, refused) in rows {
        let inspected = json!({
            "Config": { "Labels": labels }, "HostConfig": { "AutoRemove": false },
        });
        let fixtures = inspected_as(&inspected);
        let fake = Fake::serving(fixtures.path(), "1.44");
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let program = fake.command();
        let on = (WSL, Some(&program));
        let done = engine.operate(on, &id, ContainerOperation::Restart, &goes_on);
        assert_eq!(cause_of(done.await).err(), refused, "{labels}");
        assert_eq!(changes(&fake).is_empty(), refused.is_some(), "{labels}");
        let detail = engine.detail(WSL, &id).await.expect("the detail reads");
        let is_removed = refused == Some(EngineCause::RemovedAtStop);
        assert_eq!(detail.auto_remove, is_removed, "{labels}");
    }
}

#[tokio::test]
async fn a_process_that_ends_begins_no_operation_and_finishes_the_one_it_began() {
    let id = "a".repeat(64);
    let fixtures = container_that(None, Some(false));
    let kinds = [
        (EngineKind::DockerLinux, &["restart"][..]),
        (EngineKind::Podman, &["stop", "start"]),
        (WSL, &["stop", "wslc start"]),
    ];
    for (kind, parts) in kinds {
        let fake = Fake::serving(fixtures.path(), "1.44");
        let engine = fake.connect(&Limits::default()).await.expect("it connects");
        let program = fake.command();
        let on = (kind, Some(&program));
        for (operation, _) in OPERATIONS {
            let done = engine.operate(on, &id, operation, &|| true).await;
            assert_eq!(cause_of(done), Err(EngineCause::Ending), "{kind:?}");
        }
        assert_eq!(changes(&fake), [""; 0], "{kind:?}");

        let asked = AtomicUsize::new(0);
        let ends_after = || asked.fetch_add(1, Ordering::SeqCst) > 0;
        let done = engine.operate(on, &id, ContainerOperation::Restart, &ends_after);
        assert_eq!(cause_of(done.await), Ok(()), "{kind:?}");
        assert_eq!(changes(&fake), parts);
    }
}

#[tokio::test]
async fn a_start_after_a_stop_keeps_its_time_and_a_late_one_says_what_it_left() {
    let limits = Limits {
        operation: Duration::from_secs(600),
        longest_operation: Duration::from_secs(4),
        start_after_stop: Duration::from_millis(2_500),
        ..Limits::default()
    };
    let id = "a".repeat(64);
    let fixtures = container_that(Some(600), Some(false));
    // The step that never ends, the time of the whole, and what the engine was asked.
    let rows = [
        ("stop", false, 1_500..3_900, &["stop"][..]),
        ("start", true, 4_000..15_000, &["stop", "start"]),
    ];
    for (step, left_stopped, wanted, parts) in rows {
        let silent = format!("/containers/{id}/{step}=1");
        let fake = Fake::serving(fixtures.path(), "1.44").with("--silent-at", &silent);
        let engine = fake.connect(&limits).await.expect("it connects");
        let began = Instant::now();
        let on = (EngineKind::Podman, None);
        let done = engine.operate(on, &id, ContainerOperation::Restart, &goes_on);
        let done = tokio::time::timeout(PATIENCE, done).await;
        let error = done.expect("it ends").expect_err("it is late");
        let took = began.elapsed().as_millis();
        assert_eq!(error.cause(), &EngineCause::TimedOut);
        assert_eq!(error.is_left_stopped(), left_stopped, "{step}");
        assert!(wanted.contains(&took), "{step}: {took} ms");
        assert_eq!(changes(&fake), parts);
    }
}
