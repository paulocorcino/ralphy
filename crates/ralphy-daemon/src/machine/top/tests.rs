//! The frame of the top view, from rows made here.

use std::collections::BTreeMap;

use ralphy_machine::cgroup::{Container, Engine};
use ralphy_machine::top::{Ranked, Sort};
use ralphy_machine::Unknown;

use super::*;
use crate::tests::golden;

const MIB: u64 = 1024 * 1024;

fn row(pid: u32, name: &str, cpu: Known<Option<f64>>, belongs: BelongsTo) -> Row {
    let console = match belongs {
        BelongsTo::Console(id) => Some(ConsoleRef {
            id,
            label: "fincal (claude)".to_owned(),
        }),
        BelongsTo::Container(_) | BelongsTo::Service(_) | BelongsTo::Unknown => None,
    };
    Row {
        ranked: Ranked {
            pid,
            start: Some(1),
            name: Some(name.to_owned()),
            cpu,
            memory: Ok(512 * MIB),
            io: Ok(Some(4_096)),
        },
        about: About {
            path: Ok(format!("C:\\Program Files\\App\\{name}")),
            owner: Ok("HOST\\person".to_owned()),
            belongs,
            console,
        },
    }
}

/// One process the system lets this account read, and one it does not.
fn table() -> Table {
    let readable = Process {
        pid: 4_210,
        start: Some(1),
        name: Some("claude.exe".to_owned()),
        cpu_ms: Some(10),
        memory: Some(512 * MIB),
        io_bytes: None,
    };
    let refused = Process {
        pid: 4,
        cpu_ms: None,
        memory: Some(MIB),
        ..readable.clone()
    };
    Table {
        at: Instant::now(),
        processes: vec![readable, refused],
    }
}

fn reads() -> DetailReads {
    let mut refused = row(4, "System", Err(Unknown::NotAllowed), BelongsTo::Unknown);
    refused.about.path = Err(Unknown::NotAllowed);
    refused.about.owner = Err(Unknown::NotAllowed);
    refused.ranked.name = Some(String::new());
    let container = Container {
        engine: Engine::Docker,
        id: "3f8a1c0b9e2d".to_owned(),
    };
    let rows = vec![
        row(4_210, "claude.exe", Ok(Some(12.5)), BelongsTo::Console(7)),
        row(812, "node.exe", Ok(None), BelongsTo::Container(container)),
        row(
            1_064,
            "svchost.exe",
            Ok(Some(0.5)),
            BelongsTo::Service(vec!["Dnscache".to_owned()]),
        ),
        refused,
    ];
    DetailReads {
        at_ms: Some(1_766_400_000_000),
        top: TopReads {
            table: Some(table()),
            rows: Some(Ok(BTreeMap::from([(Sort::Cpu, rows)]))),
        },
        ..DetailReads::default()
    }
}

#[test]
fn the_top_frame_keeps_its_shape() {
    let frame = section(&reads(), Sorted::One(Sort::Cpu));
    assert_eq!(frame["rows"].as_array().map(Vec::len), Some(4), "{frame}");
    golden::check("machine-detail--top", frame, &[]);
}

#[test]
fn the_kernel_of_macos_stays_a_process() {
    assert!(!is_idle(0, false));
    assert!(is_idle(0, true) && !is_idle(4, true));
}

#[cfg(windows)]
#[test]
fn the_idle_time_of_windows_is_not_a_process() {
    let no_console: ConsoleOf = Box::new(|_, _| None);
    let table = read(None, &no_console).table.expect("the process table");
    let pids: Vec<u32> = table.processes.iter().map(|p| p.pid).collect();
    assert!(pids.contains(&std::process::id()));
    assert!(!pids.contains(&0));
}
