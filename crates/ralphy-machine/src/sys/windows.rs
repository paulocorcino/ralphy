//! `GetSystemTimes`, `NtQuerySystemInformation(SystemProcessorPerformanceInformation)`,
//! `GlobalMemoryStatusEx`, `GetPerformanceInfo`, the CPU name in the registry and
//! `GetLogicalProcessorInformationEx`: no handle, no privilege.

use windows_sys::w;
use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, RelationProcessorCore, MEMORYSTATUSEX,
};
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

/// The name of the CPU and its number of physical cores.
pub(crate) fn processor() -> (Known<String>, Known<u32>) {
    let cores = core_records().and_then(|records| windows::core_count(&records));
    (processor_name(), cores)
}

/// The registry value Windows writes at each start from the CPU itself.
#[expect(unsafe_code, reason = "FFI: RegGetValueW")]
fn processor_name() -> Known<String> {
    let mut name = [0u16; 128];
    let mut size = u32::try_from(size_of_val(&name))
        .ok()
        .ok_or(Unknown::Failed)?;
    // SAFETY: both strings end with a zero, `name` holds `size` writable bytes,
    // and the value's type is not asked for.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            name.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if status != 0 {
        return Err(Unknown::Failed);
    }
    let text = name.split(|unit| *unit == 0).next().unwrap_or_default();
    Ok(String::from_utf16_lossy(text))
}

/// The records of the physical cores: one per core, each with its own size.
#[expect(unsafe_code, reason = "FFI: GetLogicalProcessorInformationEx")]
fn core_records() -> Known<Vec<u8>> {
    let mut size = 0u32;
    // SAFETY: a null buffer with a size of 0 asks only for the size.
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &raw mut size)
    };
    let bytes = usize::try_from(size).ok().ok_or(Unknown::Failed)?;
    // The records hold pointer-sized fields, so the buffer has their alignment.
    let mut buffer = vec![0u64; bytes.div_ceil(size_of::<u64>())];
    // SAFETY: `buffer` holds at least `size` writable bytes, aligned for the records.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if ok == 0 {
        return Err(Unknown::Failed);
    }
    Ok(buffer
        .iter()
        .flat_map(|word| word.to_ne_bytes())
        .take(bytes)
        .collect())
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
