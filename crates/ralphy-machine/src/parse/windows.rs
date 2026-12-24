//! `GetSystemTimes`, `MEMORYSTATUSEX` and `PERFORMANCE_INFORMATION`, as plain numbers.

use crate::{CpuTimes, Known, Memory, Unknown};

/// The two fields of `MEMORYSTATUSEX` the meter reads, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryStatus {
    pub total_phys: u64,
    pub avail_phys: u64,
}

/// The commit of `PERFORMANCE_INFORMATION`: counts of pages, and the page size in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceInfo {
    pub commit_total: u64,
    pub commit_limit: u64,
    pub page_size: u64,
}

/// Used memory is total less available, as Task Manager shows it; commit is
/// its pages times the page size.
pub fn memory(status: MemoryStatus, perf: PerformanceInfo) -> Known<Memory> {
    let used = status
        .total_phys
        .checked_sub(status.avail_phys)
        .filter(|_| status.total_phys > 0)
        .ok_or(Unknown::Failed)?;
    let bytes = |pages: u64| pages.checked_mul(perf.page_size).ok_or(Unknown::Failed);
    Ok(Memory {
        used,
        total: status.total_phys,
        commit: Some((bytes(perf.commit_total)?, bytes(perf.commit_limit)?)),
        swap: None,
    })
}

/// The times of `GetSystemTimes`, or of one processor's
/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`, in 100 ns: kernel time
/// includes idle time.
pub fn cpu_times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
    let total = kernel.saturating_add(user);
    CpuTimes {
        busy: total.saturating_sub(idle),
        total,
    }
}

/// The number of records in the answer of `GetLogicalProcessorInformationEx`
/// for the physical cores. Each starts with its relation and its size in
/// bytes, two `u32`; a size that leaves the buffer makes the answer unreadable.
pub fn core_count(records: &[u8]) -> Known<u32> {
    let mut rest = records;
    let mut count = 0u32;
    while let Some(&[a, b, c, d]) = rest.get(4..8) {
        let size = u32::from_ne_bytes([a, b, c, d]);
        let size = usize::try_from(size).ok().ok_or(Unknown::Failed)?;
        rest = rest
            .get(size..)
            .filter(|_| size >= 8)
            .ok_or(Unknown::Failed)?;
        count += 1;
    }
    if count == 0 {
        return Err(Unknown::Failed);
    }
    Ok(count)
}
