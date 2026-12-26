//! The life of an engine tunnel.

use std::time::Duration;

use ralphy_containers::{EngineError, Limits};

use crate::Fake;

#[tokio::test]
async fn a_dead_tunnel_is_replaced_at_the_next_call() {
    let fake = Fake::new("docker", "1.44").with("--die-once", "/containers/json");
    let engine = fake.connect(Limits::default()).await.expect("it connects");
    assert_eq!(engine.containers().await, Err(EngineError::NotReachable));
    assert_eq!(fake.count("open"), 1);

    let list = engine.containers().await.expect("a new tunnel answers");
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
    let engine = fake.connect(limits).await.expect("it connects");
    engine.containers().await.expect("the fake has a list");
    // One tunnel served every call, so the pool kept it open between them.
    assert_eq!((fake.count("open"), fake.count("closed")), (1, 0));
    let requests = fake.requests();

    fake.wait_for("closed", 1).await;
    assert_eq!(fake.requests(), requests, "no later request closed it");
    drop(engine);
}
