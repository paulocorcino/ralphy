use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ralphy_machine::{Cpu, Known, Memory, MemoryInputs, Reading, System, Unknown, Volume, Volumes};
use serde_json::json;

use super::{Warnings, GB};
use crate::attention::{AttentionRequest, Kind};
use crate::machine::{DisksFn, Machine, ReadFn};

const GIB: u64 = 1 << 30;
/// 2026-12-22T12:00:00Z, the fake clock's start.
const START_MS: u64 = 1_797_940_800_000;

fn warnings() -> Warnings {
    Warnings::new(|| "box".to_owned())
}

/// A Windows reading whose commit is `percent` of its limit, with plenty of
/// physical memory and no low-memory notification.
fn commit_at(percent: u64) -> MemoryInputs {
    MemoryInputs {
        system: System::Windows,
        memory: Memory {
            used: 4 * GIB,
            total: 16 * GIB,
            commit: Some((percent * GIB, 100 * GIB)),
            swap: None,
        },
        pressure: Err(Unknown::NotSupported),
    }
}

/// The reading `n` of the fake clock: readings come 5 s apart.
fn tick(n: u64) -> u64 {
    START_MS + n * 5_000
}

fn one_volume(mount: &str, total: u64, free: u64) -> Volumes {
    Volumes {
        volumes: vec![Volume {
            mount: mount.to_owned(),
            total,
            free,
        }],
        unreadable: Vec::new(),
    }
}

fn ids(warnings: &Warnings) -> Vec<String> {
    warnings.requests().into_iter().map(|r| r.id).collect()
}

fn only(warnings: &Warnings) -> AttentionRequest {
    let mut requests = warnings.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    requests.remove(0)
}

#[test]
fn memory_short_for_thirty_seconds_opens_a_request() {
    let warnings = warnings();
    for n in 0..=5 {
        warnings.memory(tick(n), Some(commit_at(96)));
    }
    assert!(ids(&warnings).is_empty(), "short for 25 s opens nothing");

    warnings.memory(tick(6), Some(commit_at(96)));
    let request = only(&warnings);
    assert_eq!(request.id, "machine-memory");
    assert_eq!(request.kind, Kind::MemoryShort);
    assert_eq!(request.detail.as_deref(), Some("reserved memory"));
    assert_eq!(request.name.as_deref(), Some("box"));
    assert!(!request.dismissable);

    let broken = Warnings::new(|| "box".to_owned());
    for n in 0..=3 {
        broken.memory(tick(n), Some(commit_at(96)));
    }
    broken.memory(tick(4), Some(commit_at(50)));
    for n in 5..=10 {
        broken.memory(tick(n), Some(commit_at(96)));
    }
    assert!(
        ids(&broken).is_empty(),
        "a normal reading starts the 30 s again"
    );
}

#[test]
fn the_memory_request_ends_only_when_the_level_is_normal() {
    let warnings = warnings();
    for n in 0..=6 {
        warnings.memory(tick(n), Some(commit_at(96)));
    }
    let opened = only(&warnings);

    for n in 7..=20 {
        warnings.memory(tick(n), Some(commit_at(88)));
    }
    assert_eq!(
        only(&warnings),
        opened,
        "a low level keeps the same request"
    );

    warnings.memory(tick(21), Some(commit_at(80)));
    assert!(
        ids(&warnings).is_empty(),
        "the first normal reading ends it"
    );
}

#[test]
fn a_disk_opens_a_request_under_five_percent_and_five_gb() {
    let warnings = warnings();
    warnings.disks(START_MS, &one_volume("D:", 1_000 * GB, 40 * GB));
    assert!(ids(&warnings).is_empty(), "40 GB free is not nearly full");

    warnings.disks(START_MS, &one_volume("C:", 100 * GB, 4 * GB));
    let request = only(&warnings);
    assert_eq!(request.id, "machine-disk:C:");
    assert_eq!(request.kind, Kind::DiskNearlyFull);
    assert_eq!(request.detail.as_deref(), Some("C: has 4.0 GB free (4 %)"));
    assert_eq!(request.name.as_deref(), Some("box"));
    assert!(!request.dismissable);
}

#[test]
fn a_disk_request_ends_above_ten_percent_or_ten_gb() {
    let warnings = warnings();
    warnings.disks(START_MS, &one_volume("/", 100 * GB, 4 * GB));
    let opened = only(&warnings);

    warnings.disks(START_MS + 60_000, &one_volume("/", 100 * GB, 8 * GB));
    let still = only(&warnings);
    assert_eq!((&still.id, &still.since), (&opened.id, &opened.since));

    warnings.disks(START_MS + 120_000, &one_volume("/", 100 * GB, 11 * GB));
    assert!(ids(&warnings).is_empty(), "11 GB free ends it");
}

#[test]
fn a_disk_request_ends_when_only_one_limit_is_passed() {
    let big = warnings();
    big.disks(START_MS, &one_volume("/", 1_000 * GB, 4 * GB));
    big.disks(START_MS + 60_000, &one_volume("/", 1_000 * GB, 11 * GB));
    assert!(
        ids(&big).is_empty(),
        "11 GB free ends it, though it is 1.1 %"
    );

    let small = warnings();
    small.disks(START_MS, &one_volume("/", 50 * GB, 2 * GB));
    small.disks(START_MS + 60_000, &one_volume("/", 50 * GB, 6 * GB));
    assert!(
        ids(&small).is_empty(),
        "12 % free ends it, though it is 6 GB"
    );
}

#[test]
fn a_volume_of_zero_bytes_is_unknown_and_opens_no_request() {
    let warnings = warnings();
    warnings.disks(START_MS, &one_volume("Z:", 0, 0));
    assert!(ids(&warnings).is_empty(), "0 of 0 bytes is not a full disk");
}

#[test]
fn the_attention_reply_of_a_machine_request_keeps_its_fields() {
    let memory = warnings();
    for n in 0..=6 {
        memory.memory(tick(n), Some(commit_at(96)));
    }
    let reply = json!({ "requests": memory.requests() });
    crate::tests::golden::check("api-attention--memory-short", reply, &[]);

    let disk = warnings();
    disk.disks(START_MS, &one_volume("C:", 100 * GB, 4 * GB));
    let reply = json!({ "requests": disk.requests() });
    crate::tests::golden::check("api-attention--disk-nearly-full", reply, &[]);
}

fn reading() -> Reading {
    Reading {
        at_ms: START_MS,
        cpu: Ok(Cpu {
            busy: Some(10.0),
            cores: Vec::new(),
        }),
        memory: Err(Unknown::NotSupported),
    }
}

#[tokio::test(start_paused = true)]
async fn the_disk_check_runs_every_minute_with_no_reader() {
    let read: ReadFn = Box::new(|_| reading());
    let checks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&checks);
    let disks: DisksFn = Box::new(move || -> Known<Volumes> {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(one_volume("C:", 100 * GB, 4 * GB))
    });
    let warnings: &'static Warnings = Box::leak(Box::new(warnings()));
    let _machine = Machine::start(read, disks, warnings);

    tokio::time::sleep(Duration::from_millis(59_500)).await;
    assert_eq!(checks.load(Ordering::SeqCst), 0, "no check before a minute");
    assert!(ids(warnings).is_empty(), "no request before the check");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(checks.load(Ordering::SeqCst), 1);
    assert_eq!(
        ids(warnings),
        ["machine-disk:C:"],
        "the check feeds the warning"
    );
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(checks.load(Ordering::SeqCst), 2, "one check per minute");
}
