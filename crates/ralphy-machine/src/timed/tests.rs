use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::*;
use crate::Unknown;

#[test]
fn a_read_past_its_time_limit_is_unknown() {
    let timed = Timed::new(TIME_LIMIT);
    let (release, blocked) = mpsc::channel::<()>();
    let started = Instant::now();
    let value = timed.read(move || {
        // The fake source blocks until the test releases it.
        blocked.recv().map_or(Err(Unknown::Failed), |()| Ok(7_u32))
    });
    let took = started.elapsed();
    assert_eq!(
        value,
        Err(Unknown::TimedOut),
        "the system did not answer in time"
    );
    assert!(
        took >= TIME_LIMIT && took < TIME_LIMIT + Duration::from_millis(900),
        "{took:?}"
    );

    let second = Instant::now();
    assert_eq!(
        timed.read(|| Ok(8_u32)),
        Err(Unknown::TimedOut),
        "a read still blocked makes the next one unknown at once, with no second thread"
    );
    assert!(second.elapsed() < TIME_LIMIT, "{:?}", second.elapsed());

    release.send(()).expect("the blocked read still waits");
    let freed = Instant::now();
    while timed.is_waiting() && freed.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        timed.read(|| Ok(9_u32)),
        Ok(9),
        "the read after the release answers"
    );
}
