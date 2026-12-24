use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ralphy_machine::{Cpu, Memory, Parts, Reading, Unknown};

use super::history::{History, Point, DAY_POINTS, HOUR_POINTS};
use super::{DisksFn, Machine, ReadFn, Warnings};

const SECOND_MS: u64 = 1_000;

fn point(at_ms: u64, cpu: f64) -> Point {
    Point {
        at_ms,
        cpu: Some(cpu),
        memory: Some(50.0),
    }
}

fn memory() -> Memory {
    Memory {
        used: 4,
        total: 8,
        commit: None,
        swap: None,
    }
}

fn reading(cpu: f64) -> Reading {
    Reading {
        at_ms: 0,
        cpu: Ok(Cpu {
            busy: Some(cpu),
            cores: Vec::new(),
        }),
        memory: Ok(memory()),
    }
}

/// A source that counts its calls and gives the reading `make` builds.
fn fake(make: impl Fn() -> Reading + Send + 'static) -> (ReadFn, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let read: ReadFn = Box::new(move |_: Parts| {
        counted.fetch_add(1, Ordering::SeqCst);
        make()
    });
    (read, calls)
}

/// No local volume.
fn no_disks() -> DisksFn {
    Box::new(|| Ok(ralphy_machine::Volumes::default()))
}

/// Warnings of the test's own, never the daemon's.
fn leaked() -> &'static Warnings {
    Box::leak(Box::new(Warnings::new(|| "box".to_owned())))
}

#[test]
fn the_hour_holds_720_points_at_5_s() {
    let mut history = History::default();
    let readings = 2 * 60 * 60 / 5;
    for n in 0..readings {
        history.push(point(n * 5 * SECOND_MS, 1.0));
    }
    let hour: Vec<&Point> = history.hour().collect();
    assert_eq!(hour.len(), HOUR_POINTS);
    assert_eq!(HOUR_POINTS, 720);
    let newest = (readings - 1) * 5 * SECOND_MS;
    assert_eq!(hour.last().map(|p| p.at_ms), Some(newest));
    assert_eq!(hour.first().map(|p| p.at_ms), Some(newest - 719 * 5_000));
}

#[test]
fn the_day_holds_1440_minutes_with_mean_and_peak() {
    let mut history = History::default();
    let readings = 25 * 60 * 12;
    for n in 0..readings {
        history.push(point(n * 5 * SECOND_MS, 1.0));
    }
    assert_eq!(history.day().count(), DAY_POINTS);
    assert_eq!(DAY_POINTS, 1_440);

    let mut history = History::default();
    for (cpu, n) in [10.0, 90.0, 20.0].into_iter().zip(0_u64..) {
        history.push(point(n * 5 * SECOND_MS, cpu));
    }
    history.push(point(60_000, 5.0));
    let minute = history.day().next().expect("the first minute is closed");
    let stat = minute.cpu.expect("the cpu has readings in the minute");
    assert_eq!(minute.at_ms, 0);
    assert_eq!((stat.mean, stat.peak), (40.0, 90.0));
}

#[tokio::test(start_paused = true)]
async fn cpu_and_memory_are_read_every_5_s_with_no_reader() {
    let (read, calls) = fake(|| reading(10.0));
    let machine = Machine::start(read, no_disks(), leaked());
    tokio::time::sleep(Duration::from_millis(60_500)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 12);
    assert!(machine.latest().is_some(), "the latest reading is kept");
    assert_eq!(machine.with_history(|h| h.hour().count()), 12);
}

#[tokio::test(start_paused = true)]
async fn an_unknown_value_is_null_with_its_reason() {
    let seen = Arc::new(Mutex::new(Parts::default()));
    let asked = Arc::clone(&seen);
    let read: ReadFn = Box::new(move |parts: Parts| {
        *asked.lock().unwrap() = parts;
        Reading {
            memory: Err(Unknown::NotAllowed),
            ..reading(30.0)
        }
    });
    let machine = Machine::start(read, no_disks(), leaked());
    let mut meter = machine.subscribe();
    tokio::time::sleep(Duration::from_millis(5_500)).await;
    meter.changed().await.expect("the machine keeps its sender");
    let entry = meter.borrow().clone().expect("a reading was published");
    let json = serde_json::to_value(&entry).unwrap();
    assert_eq!(json["memory"], serde_json::Value::Null);
    assert_eq!(json["unknown"]["memory"], "not_allowed");
    assert_eq!(json["cpu"], 30.0);
    assert_eq!(json["daemon"], "local");
    assert_eq!(json["state"], "live");
    let parts = *seen.lock().unwrap();
    assert!(parts.cpu && parts.memory, "the module asks for both parts");
}
