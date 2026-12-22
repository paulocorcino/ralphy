//! `vm_statistics64`, `vm.swapusage` and the CPU ticks of `host_processor_info`,
//! as plain numbers.

use crate::{CpuTimes, Known, Memory, Unknown};

/// The page counts of `vm_statistics64` the meter reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmStatistics {
    /// `internal_page_count`
    pub internal_pages: u64,
    /// `purgeable_count`
    pub purgeable_pages: u64,
    /// `wire_count`
    pub wired_pages: u64,
    /// `compressor_page_count`
    pub compressor_pages: u64,
}

/// `xsw_usage` of `vm.swapusage`, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapUsage {
    pub total: u64,
    pub used: u64,
}

/// Used memory as Activity Monitor shows it: app memory (internal pages less
/// purgeable ones), wired and compressed, times the page size, at most
/// `memsize` (`hw.memsize`, the physical memory in bytes).
pub fn memory(stats: VmStatistics, page_size: u64, memsize: u64, swap: SwapUsage) -> Known<Memory> {
    if memsize == 0 {
        return Err(Unknown::Failed);
    }
    let pages = stats
        .internal_pages
        .saturating_sub(stats.purgeable_pages)
        .checked_add(stats.wired_pages)
        .and_then(|pages| pages.checked_add(stats.compressor_pages))
        .ok_or(Unknown::Failed)?;
    let used = pages.checked_mul(page_size).ok_or(Unknown::Failed)?;
    Ok(Memory {
        used: used.min(memsize),
        total: memsize,
        commit: None,
        swap: (swap.total > 0).then_some((swap.used, swap.total)),
    })
}

/// The `cpu_ticks` of one processor, in the order `CPU_STATE_USER`,
/// `CPU_STATE_SYSTEM`, `CPU_STATE_IDLE`, `CPU_STATE_NICE`.
pub fn cpu_times(ticks: [u32; 4]) -> CpuTimes {
    let [user, system, idle, nice] = ticks.map(u64::from);
    let busy = user + system + nice;
    CpuTimes {
        busy,
        total: busy + idle,
    }
}
