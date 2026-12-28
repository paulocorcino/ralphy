//! The counts of the images, volumes and networks of an engine.

use std::time::Duration;

use ralphy_containers::{EngineSearch, EngineState, FoundEngine, Limits, ListCounts};

use crate::{Fake, PATIENCE};

/// The engine of `fake`, whose reads wait `extra` for each of the three lists.
async fn found(fake: &Fake, extra: Duration) -> FoundEngine {
    let limits = Limits {
        search: PATIENCE,
        call: Duration::from_secs(600),
        extra,
        ..Limits::default()
    };
    let found = Box::pin(EngineSearch::of([fake.place()], limits).run()).await;
    let found = found.expect("no settings are read here").engines;
    found.into_iter().next().expect("the engine has a row")
}

#[tokio::test]
async fn a_slow_count_is_absent_and_does_not_hold_the_others() {
    let fake = Fake::new("objects", "1.44").with("--delay", "/volumes=600000");
    // Longer than the fake takes to start on a busy machine.
    let engine = found(&fake, Duration::from_secs(5)).await;

    let read = tokio::time::timeout(PATIENCE, Box::pin(engine.read_counts())).await;

    let answer = read.expect("a slow list is given up");
    assert_eq!(answer.state, EngineState::Ready);
    let counts = ListCounts {
        images: Some(5),
        volumes: None,
        networks: Some(3),
    };
    assert_eq!(answer.counts, Some(counts));
}

#[tokio::test]
async fn the_three_lists_are_read_at_the_same_time() {
    // The first list does not answer, and no limit ends the wait for it.
    let fake = Fake::new("objects", "1.44").with("--delay", "/images/json=600000");
    let engine = found(&fake, Duration::from_secs(600)).await;

    let read = tokio::spawn(async move { engine.read_counts().await });

    let asked = |path: &str| fake.requests().iter().any(|line| line.contains(path));
    let until = std::time::Instant::now() + PATIENCE;
    while !(asked("/volumes") && asked("/networks")) {
        assert!(std::time::Instant::now() < until, "{:?}", fake.requests());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    read.abort();
}
