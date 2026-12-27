//! The operations that change a container.

use std::time::{Duration, Instant};

use ralphy_containers::{ContainerOperation, EngineError, Limits};

use crate::{Fake, PATIENCE};

const OPERATIONS: [(ContainerOperation, &str); 3] = [
    (ContainerOperation::Start, "start"),
    (ContainerOperation::Stop, "stop"),
    (ContainerOperation::Restart, "restart"),
];

#[tokio::test]
async fn start_stop_and_restart_reach_the_engine() {
    for (name, api, letter) in [("docker", "1.44", "a"), ("podman", "1.40", "c")] {
        let fake = Fake::new(name, api);
        let engine = fake.connect(Limits::default()).await.expect("it connects");
        let id = letter.repeat(64);
        let before = fake.requests().len();
        for (operation, _) in OPERATIONS {
            assert_eq!(
                engine.operate(&id, operation).await,
                Ok(()),
                "{operation:?}"
            );
        }
        let wanted = OPERATIONS.map(|(_, word)| format!("POST /v{api}/containers/{id}/{word}"));
        assert_eq!(fake.requests().split_off(before), wanted);

        let gone = "f".repeat(64);
        let gone = engine.operate(&gone, ContainerOperation::Stop);
        assert_eq!(gone.await, Err(EngineError::Refused { status: 404 }));
    }

    // An engine answers 304 when the container already is so.
    let id = "a".repeat(64);
    for (operation, word) in [OPERATIONS[0], OPERATIONS[1]] {
        let already = format!("/containers/{id}/{word}=304");
        let fake = Fake::new("docker", "1.44").with("--status", &already);
        let engine = fake.connect(Limits::default()).await.expect("it connects");
        assert_eq!(engine.operate(&id, operation).await, Ok(()), "{word}");
    }
}

#[tokio::test]
async fn an_operation_can_take_longer_than_a_read() {
    let id = "a".repeat(64);
    let limits = Limits {
        call: Duration::from_millis(100),
        operation: Duration::from_millis(2_500),
        ..Limits::default()
    };
    let silent = format!("/containers/{id}/stop=1");
    let fake = Fake::new("docker", "1.44").with("--silent-at", &silent);
    let engine = fake.connect(limits).await.expect("it connects");
    let started = Instant::now();
    let stop = engine.operate(&id, ContainerOperation::Stop);
    let stopped = tokio::time::timeout(PATIENCE, stop).await;
    assert_eq!(stopped, Ok(Err(EngineError::TimedOut)));
    assert!(started.elapsed() >= limits.operation, "it had its own time");
}
