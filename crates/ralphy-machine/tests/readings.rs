//! The public API on recorded data: the parsers of every system run on every
//! system, so the Windows suite checks the Linux and macOS readings too.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::time::Duration;

use ralphy_machine::parse::{linux, macos, windows};
use ralphy_machine::{Cpu, Memory, Parts, Reader, Unknown};
use serde_json::Value;

fn number(value: &Value, key: &str) -> u64 {
    value[key]
        .as_u64()
        .expect("the fixture has each number the test reads")
}

fn fixture(json: &str) -> Value {
    serde_json::from_str(json).expect("the fixture is JSON")
}

#[test]
fn linux_cpu_busy_share_of_two_readings() {
    let earlier = linux::proc_stat(include_str!("fixtures/linux/proc_stat_a.txt"))
        .expect("the first recorded /proc/stat parses");
    let later = linux::proc_stat(include_str!("fixtures/linux/proc_stat_b.txt"))
        .expect("the second recorded /proc/stat parses");
    let cpu = Cpu::between(&earlier, &later);
    assert_eq!(cpu.busy, Some(25.0), "{cpu:?}");
    assert_eq!(
        cpu.cores,
        vec![Some(0.0), Some(0.0), Some(100.0), Some(0.0)],
        "{cpu:?}"
    );
}

#[test]
fn windows_memory_and_commit_from_recorded_values() {
    let recorded = fixture(include_str!("fixtures/windows/memory.json"));
    let status = &recorded["memory_status"];
    let perf = &recorded["performance_information"];
    let memory = windows::memory(
        windows::MemoryStatus {
            total_phys: number(status, "total_phys"),
            avail_phys: number(status, "avail_phys"),
        },
        windows::PerformanceInfo {
            commit_total: number(perf, "commit_total"),
            commit_limit: number(perf, "commit_limit"),
            page_size: number(perf, "page_size"),
        },
    );
    assert_eq!(
        memory,
        Ok(Memory {
            used: 28_053_684_224,
            total: 34_276_052_992,
            commit: Some((48_672_698_368, 61_119_598_592)),
            swap: None,
        })
    );
}

#[test]
fn meminfo_without_available_is_unknown() {
    let recorded = include_str!("fixtures/linux/meminfo.txt");
    assert_eq!(
        linux::meminfo(recorded),
        Ok(Memory {
            used: 3_887_919_104,
            total: 16_772_653_056,
            commit: None,
            swap: Some((5_055_131_648, 8_589_934_592)),
        }),
        "the recorded /proc/meminfo of the WSL machine"
    );
    let without = recorded
        .lines()
        .filter(|line| !line.starts_with("MemAvailable:"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(linux::meminfo(&without), Err(Unknown::Failed));
}

#[test]
fn macos_memory_and_swap_from_recorded_values() {
    let recorded = fixture(include_str!("fixtures/macos/memory.json"));
    let stats = &recorded["vm_statistics64"];
    let swap = &recorded["swapusage"];
    let memory = macos::memory(
        macos::VmStatistics {
            internal_pages: number(stats, "internal_page_count"),
            purgeable_pages: number(stats, "purgeable_count"),
            wired_pages: number(stats, "wire_count"),
            compressor_pages: number(stats, "compressor_page_count"),
        },
        number(&recorded, "page_size"),
        number(&recorded, "memsize"),
        macos::SwapUsage {
            total: number(swap, "xsu_total"),
            used: number(swap, "xsu_used"),
        },
    );
    assert_eq!(
        memory,
        Ok(Memory {
            used: 11_190_272_000,
            total: 17_179_869_184,
            commit: None,
            swap: Some((1_073_741_824, 2_147_483_648)),
        })
    );
}

#[test]
fn the_first_reading_has_no_cpu_rate() {
    let parts = Parts {
        cpu: true,
        memory: false,
    };
    let mut reader = Reader::new();
    let first = reader
        .read(parts)
        .cpu
        .expect("this machine gives its CPU times");
    assert_eq!(first.busy, None, "{first:?}");
    assert!(first.cores.iter().all(Option::is_none), "{first:?}");
    std::thread::sleep(Duration::from_millis(300));
    let second = reader
        .read(parts)
        .cpu
        .expect("this machine gives its CPU times");
    let busy = second.busy.expect("the second reading has a busy share");
    assert!((0.0..=100.0).contains(&busy), "{second:?}");
}

#[test]
fn meminfo_with_no_swap_has_no_swap_part() {
    let recorded = include_str!("fixtures/linux/meminfo.txt");
    let no_swap = recorded
        .lines()
        .map(|line| {
            if line.starts_with("SwapTotal:") || line.starts_with("SwapFree:") {
                line.split(':').next().unwrap_or_default().to_owned() + ": 0 kB"
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let memory = linux::meminfo(&no_swap).expect("the memory is still read");
    assert_eq!(memory.swap, None);
}

#[test]
fn macos_with_no_swap_has_no_swap_part() {
    let recorded = fixture(include_str!("fixtures/macos/memory.json"));
    let stats = &recorded["vm_statistics64"];
    let memory = macos::memory(
        macos::VmStatistics {
            internal_pages: number(stats, "internal_page_count"),
            purgeable_pages: number(stats, "purgeable_count"),
            wired_pages: number(stats, "wire_count"),
            compressor_pages: number(stats, "compressor_page_count"),
        },
        number(&recorded, "page_size"),
        number(&recorded, "memsize"),
        macos::SwapUsage { total: 0, used: 0 },
    )
    .expect("the memory is still read");
    assert_eq!(memory.swap, None);
}

#[test]
fn linux_cpu_name_and_cores_from_recorded_text() {
    let cpuinfo = "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel\t\t: 140\n\
        model name\t: 11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz\n";
    assert_eq!(
        linux::model_name(cpuinfo).as_deref(),
        Ok("11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz")
    );
    let arm = "processor\t: 0\nBogoMIPS\t: 48.00\nCPU implementer\t: 0x41\n";
    assert_eq!(linux::model_name(arm), Err(Unknown::NotSupported));

    let siblings = ["0-1\n", "0-1\n", "2-3\n", "2-3\n", "4\n"].map(str::to_owned);
    assert_eq!(linux::core_count(&siblings), Ok(3));
    assert_eq!(linux::core_count(&[]), Err(Unknown::NotSupported));
}

#[test]
fn windows_cores_are_counted_by_record() {
    let record = |size: u32| {
        let mut bytes = vec![0u8; usize::try_from(size).expect("a small size")];
        bytes[4..8].copy_from_slice(&size.to_ne_bytes());
        bytes
    };
    let records = [record(48), record(64), record(48)].concat();
    assert_eq!(windows::core_count(&records), Ok(3));
    assert_eq!(windows::core_count(&records[..100]), Err(Unknown::Failed));
    assert_eq!(windows::core_count(&[0u8; 48]), Err(Unknown::Failed));
}
