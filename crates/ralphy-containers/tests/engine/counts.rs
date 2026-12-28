//! The counts that are read with the list of the containers.

use std::time::Duration;

use ralphy_containers::{EngineSearch, EngineState, Limits, ListCounts};

use crate::{Fake, PATIENCE};

#[tokio::test]
async fn a_slow_count_is_absent_and_does_not_hold_the_containers() {
    let fake = Fake::new("objects", "1.44").with("--delay", "/volumes=600000");
    let limits = Limits {
        search: PATIENCE,
        call: Duration::from_secs(600),
        extra: Duration::from_secs(600),
        // Longer than the fake takes to start on a busy machine.
        counts_after: Duration::from_secs(5),
        ..Limits::default()
    };
    let found = EngineSearch::of([fake.place()], limits).run().await;
    let found = found.expect("no settings are read here").engines;
    let engine = found.first().expect("the engine has a row");

    let read = tokio::time::timeout(PATIENCE, engine.read()).await;

    let answer = read.expect("the containers are not held back");
    assert_eq!(answer.state, EngineState::Ready);
    let counts = ListCounts {
        containers: 4,
        images: Some(5),
        volumes: None,
        networks: Some(3),
    };
    assert_eq!(answer.counts, Some(counts));
}
