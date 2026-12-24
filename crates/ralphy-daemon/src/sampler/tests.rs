use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::time::Instant;

use super::Sampler;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Metric {
    A,
    B,
}

/// Each call of the sample function: the whole seconds since the test began,
/// and the metrics it was asked to read.
type Calls = Arc<Mutex<Vec<(u64, BTreeSet<Metric>)>>>;

fn sampler() -> (Arc<Sampler<Metric>>, Calls) {
    let calls: Calls = Arc::default();
    let start = Instant::now();
    let record = Arc::clone(&calls);
    let sampler = Sampler::new(Arc::new(move |due: &BTreeSet<Metric>| {
        let at = start.elapsed().as_secs();
        record.lock().unwrap().push((at, due.clone()));
    }));
    (sampler, calls)
}

/// The seconds at which `metric` was read.
fn reads_of(calls: &Calls, metric: Metric) -> Vec<u64> {
    let calls = calls.lock().unwrap();
    calls
        .iter()
        .filter(|(_, due)| due.contains(&metric))
        .map(|(at, _)| *at)
        .collect()
}

async fn sleep_ms(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test(start_paused = true)]
async fn no_hold_reads_nothing() {
    let (_sampler, calls) = sampler();
    sleep_ms(60_000).await;
    assert!(calls.lock().unwrap().is_empty(), "read with no hold");
}

#[tokio::test(start_paused = true)]
async fn each_metric_runs_at_its_own_interval() {
    let (sampler, calls) = sampler();
    let _a = sampler.hold(Metric::A, Duration::from_secs(2));
    let _b = sampler.hold(Metric::B, Duration::from_secs(10));
    sleep_ms(20_500).await;
    assert_eq!(
        reads_of(&calls, Metric::A),
        [2, 4, 6, 8, 10, 12, 14, 16, 18, 20]
    );
    assert_eq!(reads_of(&calls, Metric::B), [10, 20]);
    let both = BTreeSet::from([Metric::A, Metric::B]);
    let calls = calls.lock().unwrap();
    let together: Vec<u64> = calls
        .iter()
        .filter(|(_, due)| *due == both)
        .map(|(at, _)| *at)
        .collect();
    assert_eq!(
        together,
        [10, 20],
        "the metrics due at one instant share one call"
    );
    assert_eq!(calls.len(), 10, "one call per instant");
}

#[tokio::test(start_paused = true)]
async fn a_metric_runs_at_its_smallest_held_interval() {
    let (sampler, calls) = sampler();
    let fast = sampler.hold(Metric::A, Duration::from_secs(2));
    let _slow = sampler.hold(Metric::A, Duration::from_secs(10));
    sleep_ms(10_500).await;
    assert_eq!(reads_of(&calls, Metric::A), [2, 4, 6, 8, 10]);
    drop(fast);
    sleep_ms(20_000).await;
    assert_eq!(reads_of(&calls, Metric::A), [2, 4, 6, 8, 10, 20, 30]);
}

#[tokio::test(start_paused = true)]
async fn a_permanent_hold_runs_with_no_reader() {
    let (sampler, calls) = sampler();
    sampler.hold_forever(Metric::A, Duration::from_secs(5));
    sleep_ms(60_500).await;
    assert_eq!(reads_of(&calls, Metric::A).len(), 12);
    assert_eq!(reads_of(&calls, Metric::B), [0u64; 0]);
}

#[tokio::test(start_paused = true)]
async fn the_last_dropped_hold_stops_the_reads() {
    let (sampler, calls) = sampler();
    let a = sampler.hold(Metric::A, Duration::from_secs(2));
    let b = sampler.hold(Metric::B, Duration::from_secs(3));
    sleep_ms(4_500).await;
    drop(a);
    sleep_ms(2_000).await;
    assert_eq!(
        reads_of(&calls, Metric::B),
        [3, 6],
        "B runs while it is held"
    );
    drop(b);
    let before = calls.lock().unwrap().len();
    sleep_ms(60_000).await;
    assert_eq!(
        calls.lock().unwrap().len(),
        before,
        "read after the last hold dropped"
    );
}
