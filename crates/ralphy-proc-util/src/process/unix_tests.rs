use std::path::PathBuf;

use super::macos::{entry_from_raw, listed_pids, RawTask, RawTaskInfo};
use super::{proc_dir, IoCounters, ProcessEntry, StartTime};
use crate::container::stat::{boot_time_s, start_ms};

/// The clock ticks a second of the recorded tree, as `sysconf` gives on Linux.
const TICKS_PER_S: u64 = 100;

/// A `/proc` tree written by hand from proc(5): three processes, a `net`
/// directory that is no process, and `stat` with `btime`.
fn tree() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/proc_tree")
}

fn recorded() -> Vec<ProcessEntry> {
    proc_dir::table(&tree(), Some(TICKS_PER_S)).expect("the recorded tree is read")
}

fn entry(table: &[ProcessEntry], pid: u32) -> &ProcessEntry {
    table
        .iter()
        .find(|entry| entry.pid == pid)
        .expect("the pid is in the recorded tree")
}

#[test]
fn the_proc_dir_reader_reads_a_recorded_tree() {
    let table = recorded();
    let facts: Vec<_> = table
        .iter()
        .map(|e| {
            let start = e.start.map(StartTime::stored);
            (
                e.pid,
                e.parent,
                e.name.as_deref(),
                start,
                e.memory,
                e.cpu_ms,
            )
        })
        .collect();
    assert_eq!(
        facts,
        [
            (
                1,
                Some(0),
                Some("initd"),
                Some(5),
                Some(12_000 * 1024),
                Some(4_600)
            ),
            (
                412,
                Some(1),
                Some("shell"),
                Some(98_765),
                Some(3_264 * 1024),
                Some(2_000)
            ),
            (
                977,
                Some(412),
                Some("worker (2)"),
                Some(123_456),
                Some(51_200 * 1024),
                Some(10_000)
            ),
        ]
    );
    assert!(table.iter().all(|e| e.commit.is_none()), "{table:?}");
    let boot = boot_time_s(&std::fs::read_to_string(tree().join("stat")).expect("stat"));
    let worker_start = entry(&table, 977).start.map(StartTime::stored);
    assert_eq!(
        worker_start.and_then(|ticks| start_ms(ticks, boot?, TICKS_PER_S)),
        Some(1_769_904_000_000 + 1_234_560)
    );
}

#[test]
fn an_unreadable_io_file_gives_unknown_io() {
    let table = recorded();
    assert_eq!(entry(&table, 1).io, None);
    assert_eq!(
        entry(&table, 412).io,
        Some(IoCounters {
            read_bytes: 323_934_931,
            write_bytes: 323_929_600,
            other_bytes: None,
        })
    );
}

#[test]
fn a_macos_process_of_another_user_has_unknown_facts() {
    let refused = RawTask {
        pid: 88,
        parent: 1,
        task: None,
    };
    let expected = ProcessEntry {
        pid: 88,
        parent: Some(1),
        start: None,
        name: None,
        cpu_ms: None,
        memory: None,
        commit: None,
        io: None,
    };
    assert_eq!(entry_from_raw(refused, Some((1, 1))), expected);

    let own = RawTask {
        pid: 90,
        parent: 88,
        task: Some(RawTaskInfo {
            name: Some("editor".to_owned()),
            start_s: 1_769_904_000,
            start_us: 250_000,
            cpu_ticks: 3_000_000_000,
            resident: 1 << 24,
        }),
    };
    let own = entry_from_raw(own, Some((125, 3)));
    assert_eq!(
        own.start.map(StartTime::stored),
        Some(1_769_904_000_250_000)
    );
    assert_eq!(own.cpu_ms, Some(125_000));
    assert_eq!(
        (own.name.as_deref(), own.memory),
        (Some("editor"), Some(1 << 24))
    );
}

#[test]
fn the_listed_pids_are_the_filled_bytes_without_empty_slots() {
    // `proc_listpids` gives a count of bytes; slots past it are stale.
    let buf = [501, 0, 733, -1, 902, 77];
    assert_eq!(listed_pids(&buf, 5 * size_of::<i32>()), [501, 733, 902]);
}
