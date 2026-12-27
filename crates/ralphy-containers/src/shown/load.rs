//! The load of a container, as `docker stats` shows it.

use std::collections::BTreeMap;
use std::time::Duration;

use bollard::models::{ContainerMemoryStats, ContainerNetworkStats, ContainerStatsResponse};
use jiff::Timestamp;
use serde::Serialize;

/// The load of the running containers of an engine at one time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoadSample {
    pub containers: Vec<ContainerLoad>,
    /// By container ID: the next sample makes its CPU percent from it.
    cpu: BTreeMap<String, CpuTime>,
}

/// The load of one container. A number that the engine did not report is `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ContainerLoad {
    pub id: String,
    /// In percent of one core: 150 is one and a half cores. `None` until there
    /// are two samples of the container.
    pub cpu: Option<f64>,
    /// In bytes, as every size here.
    pub memory: Option<u64>,
    pub memory_limit: Option<u64>,
    /// The totals since the container started, as the two of the disk.
    pub net_in: Option<u64>,
    pub net_out: Option<u64>,
    pub disk_read: Option<u64>,
    pub disk_write: Option<u64>,
    pub pids: Option<u64>,
}

/// The CPU time that a container had used at one time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuTime {
    used: Duration,
    at: Timestamp,
}

/// Adds the load of the container `id` to `sample`.
pub(crate) fn container_load(
    sample: &mut LoadSample,
    id: String,
    stats: &ContainerStatsResponse,
    previous: Option<&LoadSample>,
) {
    let now = cpu_time(stats);
    let before = previous.and_then(|sample| sample.cpu.get(&id));
    let (disk_read, disk_write) = disk(stats);
    let networks = stats.networks.as_ref();
    let received = |net: &ContainerNetworkStats| net.rx_bytes;
    let sent = |net: &ContainerNetworkStats| net.tx_bytes;
    sample.containers.push(ContainerLoad {
        cpu: before
            .zip(now.as_ref())
            .and_then(|(before, now)| percent(before, now)),
        memory: stats.memory_stats.as_ref().and_then(memory),
        memory_limit: stats.memory_stats.as_ref().and_then(|memory| memory.limit),
        net_in: networks.and_then(|all| total(all.values().map(received))),
        net_out: networks.and_then(|all| total(all.values().map(sent))),
        disk_read,
        disk_write,
        pids: stats.pids_stats.as_ref().and_then(|pids| pids.current),
        id: id.clone(),
    });
    if let Some(now) = now {
        sample.cpu.insert(id, now);
    }
}

fn percent(before: &CpuTime, now: &CpuTime) -> Option<f64> {
    // A container that started again counts from zero.
    let used = now.used.checked_sub(before.used)?;
    let elapsed = now.at.duration_since(before.at).as_secs_f64();
    (elapsed > 0.0).then(|| used.as_secs_f64() / elapsed * 100.0)
}

fn cpu_time(stats: &ContainerStatsResponse) -> Option<CpuTime> {
    let used = stats.cpu_stats.as_ref()?.cpu_usage.as_ref()?.total_usage?;
    // Windows counts in steps of 100 ns.
    let unit = if is_windows(stats) { 100 } else { 1 };
    Some(CpuTime {
        used: Duration::from_nanos(used.saturating_mul(unit)),
        at: stats.read.as_ref()?.parse().ok()?,
    })
}

/// Only a Windows container reports the processors in this field.
fn is_windows(stats: &ContainerStatsResponse) -> bool {
    stats.num_procs.is_some_and(|count| count > 0)
}

/// The memory without the file cache, which the kernel takes back when it needs
/// it. The first name is of cgroup v1, the second of v2.
fn memory(stats: &ContainerMemoryStats) -> Option<u64> {
    let Some(usage) = stats.usage else {
        return stats.privateworkingset;
    };
    let cache = |name: &str| stats.stats.as_ref()?.get(name).copied();
    let cached = cache("total_inactive_file").or_else(|| cache("inactive_file"));
    Some(usage.checked_sub(cached.unwrap_or(0)).unwrap_or(usage))
}

/// The bytes read and the bytes written.
fn disk(stats: &ContainerStatsResponse) -> (Option<u64>, Option<u64>) {
    if is_windows(stats) {
        let storage = stats.storage_stats.as_ref();
        return (
            storage.and_then(|disk| disk.read_size_bytes),
            storage.and_then(|disk| disk.write_size_bytes),
        );
    }
    let entries = stats
        .blkio_stats
        .as_ref()
        .and_then(|disk| disk.io_service_bytes_recursive.as_deref())
        .unwrap_or_default();
    // Docker writes `read` with cgroup v2, and `Read` with v1.
    let of = |name: &str| {
        let same = entries.iter().filter(|entry| {
            let operation = entry.op.as_deref().unwrap_or_default();
            operation.eq_ignore_ascii_case(name)
        });
        total(same.map(|entry| entry.value))
    };
    (of("read"), of("write"))
}

/// The sum of the numbers that were reported; `None` when none was.
fn total(numbers: impl Iterator<Item = Option<u64>>) -> Option<u64> {
    numbers.flatten().reduce(u64::saturating_add)
}
