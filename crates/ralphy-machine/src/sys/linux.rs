//! `/proc/stat` and `/proc/meminfo`.

use std::io::ErrorKind;

use crate::parse::linux;
use crate::{CpuSample, Known, Machine, Memory, Unknown};

pub(crate) fn cpu() -> Known<CpuSample> {
    linux::proc_stat(&read("/proc/stat")?)
}

pub(crate) fn memory() -> Known<Memory> {
    linux::meminfo(&read("/proc/meminfo")?)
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
