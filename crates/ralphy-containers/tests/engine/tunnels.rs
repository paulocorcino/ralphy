//! The life of an engine tunnel.

use std::time::{Duration, Instant};

use ralphy_containers::{EngineCause, EngineKind, Limits};

use crate::{cause_of, Fake, PATIENCE};

#[tokio::test]
async fn a_dead_tunnel_is_replaced_at_the_next_call() {
    let fake = Fake::new("docker", "1.44").with("--die-once", "/containers/json");
    let engine = fake.connect(&Limits::default()).await.expect("it connects");
    let died = cause_of(engine.containers(EngineKind::DockerLinux).await);
    assert_eq!(died, Err(EngineCause::NotReachable));
    assert_eq!(fake.count("open"), 1);

    let list = engine
        .containers(EngineKind::DockerLinux)
        .await
        .expect("a new tunnel answers");
    assert_eq!(list.containers.len(), 2);
    assert_eq!(fake.count("open"), 2);
}

#[tokio::test]
async fn an_idle_tunnel_is_closed_by_the_pool_timer() {
    let fake = Fake::new("docker", "1.44");
    let limits = Limits {
        idle: Duration::from_secs(1),
        ..Limits::default()
    };
    let engine = fake.connect(&limits).await.expect("it connects");
    engine
        .containers(EngineKind::DockerLinux)
        .await
        .expect("the fake has a list");
    // One tunnel served every call, so the pool kept it open between them.
    assert_eq!((fake.count("open"), fake.count("closed")), (1, 0));
    let requests = fake.requests();

    fake.wait_for("closed", 1).await;
    assert_eq!(fake.requests(), requests, "no later request closed it");
    drop(engine);
}

#[tokio::test]
async fn a_tunnel_program_that_does_not_end_is_killed() {
    let fake = Fake::new("docker", "1.44").with("--outlives", "60000");
    let limits = Limits {
        tunnel_exit: Duration::from_secs(1),
        ..Limits::default()
    };
    let engine = fake.connect(&limits).await.expect("it connects");
    let closing = Instant::now();
    drop(engine);
    fake.wait_for("closed", 1).await;
    fake.wait_for("still", 1).await;

    // It writes a line every 50 ms while it runs.
    let until = Instant::now() + PATIENCE;
    let mut before = 0;
    while fake.count("still") != before {
        assert!(Instant::now() < until, "the program still runs");
        before = fake.count("still");
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    assert!(closing.elapsed() >= limits.tunnel_exit, "it had its time");
}
