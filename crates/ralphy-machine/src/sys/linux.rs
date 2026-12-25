//! `/proc/stat`, `/proc/meminfo`, `/proc/cpuinfo` and the CPU topology of `/sys`.

use std::io::ErrorKind;

use crate::parse::linux;
use crate::{CpuSample, Known, Machine, Memory, Unknown};

pub(crate) fn cpu() -> Known<CpuSample> {
    linux::proc_stat(&read("/proc/stat")?)
}

pub(crate) fn memory() -> Known<Memory> {
    linux::meminfo(&read("/proc/meminfo")?)
}

/// The name of the CPU and its number of physical cores.
pub(crate) fn processor() -> (Known<String>, Known<u32>) {
    let name = read("/proc/cpuinfo").and_then(|text| linux::model_name(&text));
    (
        name,
        core_siblings().and_then(|lists| linux::core_count(&lists)),
    )
}

/// The logical processors of the core of each processor that is on.
fn core_siblings() -> Known<Vec<String>> {
    let cpus = std::fs::read_dir("/sys/devices/system/cpu").map_err(|e| reason(e.kind()))?;
    let lists = cpus.filter_map(|cpu| {
        let list = cpu.ok()?.path().join("topology/thread_siblings_list");
        std::fs::read_to_string(list).ok()
    });
    Ok(lists.collect())
}

pub(crate) fn describe() -> Machine {
    let logical_cpus = cpu().and_then(|sample| {
        u32::try_from(sample.cores.len())
            .ok()
            .ok_or(Unknown::Failed)
    });
    Machine {
        logical_cpus,
        memory_total: read("/proc/meminfo").and_then(|text| linux::mem_total(&text)),
    }
}

fn read(path: &str) -> Known<String> {
    std::fs::read_to_string(path).map_err(|error| reason(error.kind()))
}

fn reason(kind: ErrorKind) -> Unknown {
    if kind == ErrorKind::PermissionDenied {
        Unknown::NotAllowed
    } else if kind == ErrorKind::NotFound {
        Unknown::NotSupported
    } else {
        Unknown::Failed
    }
}
