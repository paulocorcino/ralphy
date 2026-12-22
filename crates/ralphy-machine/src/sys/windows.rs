//! `GetSystemTimes`, `NtQuerySystemInformation(SystemProcessorPerformanceInformation)`,
//! `GlobalMemoryStatusEx` and `GetPerformanceInfo`: no handle, no privilege.

use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetActiveProcessorCount, GetSystemTimes, ALL_PROCESSOR_GROUPS,
};
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;

use crate::parse::windows::{self, MemoryStatus, PerformanceInfo};
use crate::{CpuSample, CpuTimes, Known, Machine, Memory, Unknown};

/// The processors of one processor group, the most the per-core call reports.
const GROUP_PROCESSORS: usize = 64;

pub(crate) fn cpu() -> Known<CpuSample> {
    Ok(CpuSample {
        total: system_times()?,
        cores: processor_times()?,
    })
}

pub(crate) fn memory() -> Known<Memory> {
    windows::memory(memory_status()?, performance_info()?)
}

#[expect(unsafe_code, reason = "FFI: GetActiveProcessorCount")]
pub(crate) fn describe() -> Machine {
    // SAFETY: the call takes a plain integer and touches no memory.
    let count = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) };
    Machine {
        logical_cpus: if count == 0 {
            Err(Unknown::Failed)
        } else {
            Ok(count)
        },
        memory_total: memory_status().map(|status| status.total_phys),
    }
}

#[expect(unsafe_code, reason = "FFI: GetSystemTimes")]
fn system_times() -> Known<CpuTimes> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the three FILETIMEs are valid, writable out pointers.
    let ok = unsafe { GetSystemTimes(&raw mut idle, &raw mut kernel, &raw mut user) };
    if ok == 0 {
        return Err(Unknown::Failed);
    }
    Ok(windows::cpu_times(
        filetime(idle),
        filetime(kernel),
        filetime(user),
    ))
}

fn filetime(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

#[expect(unsafe_code, reason = "FFI: NtQuerySystemInformation")]
fn processor_times() -> Known<Vec<CpuTimes>> {
    let mut info = vec![SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); GROUP_PROCESSORS];
    let size = u32::try_from(size_of_val(info.as_slice()))
        .ok()
        .ok_or(Unknown::Failed)?;
    let mut written = 0u32;
    // SAFETY: `info` holds `size` writable bytes, the size passed, and
    // `written` is a valid out pointer.
    let status = unsafe {
        NtQuerySystemInformation(
            SystemProcessorPerformanceInformation,
            info.as_mut_ptr().cast(),
            size,
            &raw mut written,
        )
    };
    if status < 0 {
        return Err(Unknown::Failed);
    }
    let count = usize::try_from(written).ok().ok_or(Unknown::Failed)?
        / size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>();
    info.iter()
        .take(count)
        .map(|processor| {
            let time = |value: i64| u64::try_from(value).ok().ok_or(Unknown::Failed);
            Ok(windows::cpu_times(
                time(processor.IdleTime)?,
                time(processor.KernelTime)?,
                time(processor.UserTime)?,
            ))
        })
        .collect()
}

#[expect(unsafe_code, reason = "FFI: GlobalMemoryStatusEx")]
fn memory_status() -> Known<MemoryStatus> {
    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>())
            .ok()
            .ok_or(Unknown::Failed)?,
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: `status` is a valid, writable MEMORYSTATUSEX whose `dwLength` is its size.
    if unsafe { GlobalMemoryStatusEx(&raw mut status) } == 0 {
        return Err(Unknown::Failed);
    }
    Ok(MemoryStatus {
        total_phys: status.ullTotalPhys,
        avail_phys: status.ullAvailPhys,
    })
}

#[expect(unsafe_code, reason = "FFI: GetPerformanceInfo")]
fn performance_info() -> Known<PerformanceInfo> {
    let mut info = PERFORMANCE_INFORMATION::default();
    let size = u32::try_from(size_of::<PERFORMANCE_INFORMATION>())
        .ok()
        .ok_or(Unknown::Failed)?;
    // SAFETY: `info` is a valid, writable PERFORMANCE_INFORMATION of `size` bytes.
    if unsafe { GetPerformanceInfo(&raw mut info, size) } == 0 {
        return Err(Unknown::Failed);
    }
    let number = |value: usize| u64::try_from(value).ok().ok_or(Unknown::Failed);
    Ok(PerformanceInfo {
        commit_total: number(info.CommitTotal)?,
        commit_limit: number(info.CommitLimit)?,
        page_size: number(info.PageSize)?,
    })
}
