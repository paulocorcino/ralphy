//! The reader of a `/proc`-shaped directory given as a path, free of `cfg`,
//! so a tree recorded in `tests/fixtures/` drives it on every platform.

use std::fs;
use std::io;
use std::path::Path;

use super::{IoCounters, ProcessEntry, StartTime};
use crate::container::stat::ProcStat;
use crate::container::stat::{io_bytes, parse_stat, stat_name, ticks_to_ms, vm_rss_bytes};

/// Every process under `root`, by pid. A process that ends between the list
/// and its read is left out. `ticks_per_s` is the unit of the CPU times.
pub(crate) fn table(root: &Path, ticks_per_s: Option<u64>) -> io::Result<Vec<ProcessEntry>> {
    Ok(pids(root)?
        .into_iter()
        .filter_map(|pid| entry(root, pid, ticks_per_s))
        .collect())
}

/// The `stat` line of every process under `root`, by pid.
pub(crate) fn stats(root: &Path) -> io::Result<Vec<ProcStat>> {
    Ok(pids(root)?
        .into_iter()
        .filter_map(|pid| stat(root, pid))
        .collect())
}

/// The process `pid` under `root`, or `None` when it has ended. Its I/O is
/// unknown when `io` cannot be read: proc(5) lets only its owner read it.
pub(crate) fn entry(root: &Path, pid: u32, ticks_per_s: Option<u64>) -> Option<ProcessEntry> {
    let dir = root.join(pid.to_string());
    let line = read(&dir.join("stat"))?;
    let stat = parse_stat(&line)?;
    Some(ProcessEntry {
        pid,
        parent: Some(stat.parent),
        start: Some(StartTime::from_stored(stat.start_ticks)),
        name: stat_name(&line).map(str::to_owned),
        cpu_ms: ticks_per_s.and_then(|per_s| ticks_to_ms(stat.cpu_ticks, per_s)),
        memory: read(&dir.join("status")).as_deref().and_then(vm_rss_bytes),
        commit: None,
        io: read(&dir.join("io"))
            .as_deref()
            .and_then(io_bytes)
            .map(|(read_bytes, write_bytes)| IoCounters {
                read_bytes,
                write_bytes,
                other_bytes: None,
            }),
    })
}

/// The `stat` line of the process `pid` under `root`, or `None` when it has ended.
pub(crate) fn stat(root: &Path, pid: u32) -> Option<ProcStat> {
    parse_stat(&read(&root.join(pid.to_string()).join("stat"))?)
}

/// The pids under `root`, in order: `self`, `net` and the other entries
/// whose name is not a number are no process.
fn pids(root: &Path) -> io::Result<Vec<u32>> {
    let mut pids = Vec::new();
    for entry in fs::read_dir(root)? {
        let name = entry?.file_name();
        let pid = name
            .to_str()
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()));
        if let Some(pid) = pid.and_then(|n| n.parse().ok()) {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    Ok(pids)
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}
