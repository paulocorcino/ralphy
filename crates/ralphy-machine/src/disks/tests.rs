use std::time::Duration;

use serde_json::Value;

use super::*;
use crate::Unknown;

const ONE_SECOND: Duration = Duration::from_secs(1);

fn reading(json: &Value, which: &str) -> Vec<Value> {
    json[which]
        .as_array()
        .cloned()
        .expect("the fixture has the first and the second reading")
}

fn number(value: &Value, key: &str) -> u64 {
    value[key]
        .as_u64()
        .expect("the fixture has each number the test reads")
}

/// The name, busy share and the two speeds of one disk.
type Summary<'a> = (&'a str, Known<Option<f64>>, Option<u64>, Option<u64>);

/// The summary of each disk, in the order read.
fn summary(disks: &[Disk]) -> Vec<Summary<'_>> {
    disks
        .iter()
        .map(|disk| {
            (
                disk.name.as_str(),
                disk.busy,
                disk.read_per_second,
                disk.written_per_second,
            )
        })
        .collect()
}

#[test]
fn two_diskstats_readings_give_busy_and_bytes_per_second() {
    let first = linux::diskstats(include_str!("../../tests/fixtures/disks/diskstats-a.txt"));
    let second = linux::diskstats(include_str!("../../tests/fixtures/disks/diskstats-b.txt"));
    let disks = between(&first, &second, ONE_SECOND);
    assert_eq!(
        summary(&disks),
        [
            ("sda", Ok(Some(25.0)), Some(1_048_576), Some(2_097_152)),
            ("nvme0n1", Ok(Some(50.0)), Some(0), Some(512_000)),
        ]
    );
}

fn windows_reading(records: &[Value]) -> Vec<DiskCounters> {
    records
        .iter()
        .map(|record| {
            windows::counters(
                u32::try_from(number(record, "disk")).expect("a small disk number"),
                windows::Performance {
                    bytes_read: number(record, "bytes_read"),
                    bytes_written: number(record, "bytes_written"),
                    idle_time: number(record, "idle_time"),
                    query_time: number(record, "query_time"),
                },
            )
        })
        .collect()
}

#[test]
fn two_windows_disk_records_give_busy_and_bytes_per_second() {
    let json: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/disks/windows-disk-perf.json"
    ))
    .expect("the fixture is JSON");
    let first = windows_reading(&reading(&json, "first"));
    let second = windows_reading(&reading(&json, "second"));
    let disks = between(&first, &second, ONE_SECOND);
    assert_eq!(
        summary(&disks),
        [
            ("Disk 0", Ok(Some(25.0)), Some(1_048_576), Some(524_288)),
            ("Disk 1", Ok(Some(0.0)), Some(0), Some(0)),
        ]
    );
}

fn macos_reading(records: &[Value]) -> Vec<DiskCounters> {
    records
        .iter()
        .filter_map(|record| {
            let statistics = &record["statistics"];
            macos::counters(record["bsd_name"].as_str().expect("a BSD name"), |key| {
                statistics[key].as_u64()
            })
        })
        .collect()
}

#[test]
fn two_macos_disk_statistics_give_bytes_per_second() {
    let json: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/disks/macos-block-storage.json"
    ))
    .expect("the fixture is JSON");
    let first = macos_reading(&reading(&json, "first"));
    let second = macos_reading(&reading(&json, "second"));
    let disks = between(&first, &second, ONE_SECOND);
    assert_eq!(
        summary(&disks),
        [
            (
                "disk0",
                Err(Unknown::NotSupported),
                Some(4_194_304),
                Some(1_048_576)
            ),
            ("disk4", Err(Unknown::NotSupported), Some(0), Some(0)),
        ]
    );
}

fn disk(read: u64, written: u64, idle: u64, query: u64) -> DiskCounters {
    DiskCounters {
        name: "Disk 0".to_owned(),
        model: None,
        size: None,
        read_bytes: read,
        written_bytes: written,
        busy: BusyTime::Idle { idle, query },
    }
}

#[test]
fn a_counter_that_went_back_gives_no_rate() {
    let earlier = disk(10_000, 10_000, 5_000_000, 20_000_000);
    let reset = disk(4_000, 12_000, 1_000_000, 30_000_000);
    let disks = between(&[earlier], &[reset], ONE_SECOND);
    assert_eq!(
        summary(&disks),
        [("Disk 0", Ok(None), None, Some(2_000))],
        "a lower read count and a lower idle time give no rate, never a negative one"
    );
}

#[test]
fn a_windows_volume_names_each_disk_of_its_extents_once() {
    let extents = |disks: &[u32]| {
        let count = u32::try_from(disks.len()).expect("a short list");
        let mut bytes = u64::from(count).to_ne_bytes().to_vec();
        for disk in disks {
            bytes.extend(u64::from(*disk).to_ne_bytes());
            bytes.extend([7_u8; 16]);
        }
        bytes
    };
    assert_eq!(
        windows::extent_disks(&extents(&[1])),
        Some(vec!["Disk 1".to_owned()])
    );
    assert_eq!(
        windows::extent_disks(&extents(&[0, 2, 0])),
        Some(vec!["Disk 0".to_owned(), "Disk 2".to_owned()])
    );
    assert_eq!(windows::extent_disks(&[1, 0]), None, "a cut answer");
}

#[test]
fn wsl_shows_only_the_disks_of_its_own_volumes() {
    let named = |name: &str| DiskCounters {
        name: name.to_owned(),
        ..disk(0, 0, 0, 0)
    };
    let shown = |wsl, own: &[&str]| -> Vec<String> {
        let own: Vec<String> = own.iter().map(|&name| name.to_owned()).collect();
        let disks = linux::shown(vec![named("sda"), named("sdd")], wsl, &own);
        disks.into_iter().map(|disk| disk.name).collect()
    };
    assert_eq!(shown(true, &["sdd"]), ["sdd"]);
    assert_eq!(shown(true, &[]), ["sda", "sdd"], "no known volume");
    assert_eq!(shown(false, &["sdd"]), ["sda", "sdd"], "a real machine");
    assert!(linux::is_wsl("6.18.58.1-microsoft-standard-WSL2\n"));
    assert!(!linux::is_wsl("6.8.0-48-generic\n"));
}
