//! The ranking of two process tables into rates.

use std::time::Duration;

use crate::top::{rank, Process, Ranked, Sort};

const FIVE_SECONDS: Duration = Duration::from_secs(5);
const MIB: u64 = 1024 * 1024;

fn process(pid: u32, start: u64, cpu_ms: u64, memory: u64, io_bytes: u64) -> Process {
    Process {
        pid,
        start: Some(start),
        name: Some(format!("p{pid}.exe")),
        cpu_ms: Some(cpu_ms),
        memory: Some(memory),
        io_bytes: Some(io_bytes),
    }
}

fn pids(ranked: &[Ranked]) -> Vec<u32> {
    ranked.iter().map(|row| row.pid).collect()
}

#[test]
fn two_tables_give_the_cpu_share_of_the_whole_machine() {
    let previous = [
        process(10, 1, 1_000, 300 * MIB, 0),
        process(20, 2, 1_000, 200 * MIB, 0),
        process(30, 3, 1_000, 100 * MIB, 0),
    ];
    // 5 s on 4 CPUs is 20 000 ms of CPU time: 2 500 ms is 12.5 %, 10 000 ms
    // is 50 %, and 25 000 ms is more than the machine has.
    let now = [
        process(10, 1, 3_500, 300 * MIB, 5 * MIB),
        process(20, 2, 11_000, 200 * MIB, 10 * MIB),
        process(30, 3, 26_000, 100 * MIB, 0),
    ];

    let ranked = rank(&previous, &now, FIVE_SECONDS, 4, Sort::Cpu);

    assert_eq!(pids(&ranked), [30, 20, 10], "sorted by CPU");
    let shares: Vec<_> = ranked.iter().map(|row| row.cpu).collect();
    assert_eq!(shares, [Ok(Some(100.0)), Ok(Some(50.0)), Ok(Some(12.5))]);
    assert_eq!(ranked[1].io, Ok(Some(2 * MIB)), "10 MiB in 5 s");
    assert_eq!(ranked[1].memory, Ok(200 * MIB));
    assert_eq!(ranked[1].name.as_deref(), Some("p20.exe"));
}

#[test]
fn a_new_process_has_unknown_rates() {
    let previous = [process(10, 1, 1_000, MIB, 100)];
    // Pid 10 started again: another start time is another process.
    let now = [
        process(10, 7, 4_000, MIB, 900),
        process(40, 4, 9_000, MIB, 900),
    ];

    let ranked = rank(&previous, &now, FIVE_SECONDS, 4, Sort::Cpu);

    assert_eq!(ranked.len(), 2);
    for row in &ranked {
        assert_eq!(row.cpu, Ok(None), "pid {}: no earlier CPU time", row.pid);
        assert_eq!(row.io, Ok(None), "pid {}: no earlier I/O", row.pid);
        assert_eq!(
            row.memory,
            Ok(MIB),
            "pid {}: memory needs one table",
            row.pid
        );
    }
}
