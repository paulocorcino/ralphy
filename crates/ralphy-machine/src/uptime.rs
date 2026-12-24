//! The up time of the machine and its counts of processes and threads, where
//! one cheap call gives them (ADR-0107 D5). A count the system does not give
//! in one call is unknown: walking every process is a later reader's work.

use crate::Known;

/// How long the machine has run, and how many processes and threads it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Uptime {
    pub up_seconds: Known<u64>,
    pub processes: Known<u32>,
    pub threads: Known<u32>,
}

/// The up time and the counts of this machine, read now.
pub fn read() -> Uptime {
    native::read()
}

/// `/proc/uptime` and `/proc/loadavg` (proc(5)).
pub mod linux {
    use crate::{Known, Unknown};

    /// The whole seconds of the first field of `/proc/uptime`.
    pub fn up_seconds(uptime: &str) -> Known<u64> {
        let seconds = uptime.split_whitespace().next().ok_or(Unknown::Failed)?;
        let whole = seconds.split('.').next().unwrap_or(seconds);
        whole.parse().or(Err(Unknown::Failed))
    }

    /// The scheduling entities of the fourth field of `/proc/loadavg`
    /// (`running/total`): every thread of every process.
    pub fn threads(loadavg: &str) -> Known<u32> {
        let field = loadavg.split_whitespace().nth(3).ok_or(Unknown::Failed)?;
        let (_, total) = field.split_once('/').ok_or(Unknown::Failed)?;
        total.parse().or(Err(Unknown::Failed))
    }
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;

    use super::Uptime;
    use crate::{Known, Unknown};

    #[expect(unsafe_code, reason = "FFI: GetTickCount64")]
    pub(super) fn read() -> Uptime {
        // SAFETY: the call takes no argument and touches no memory.
        let up_ms = unsafe { GetTickCount64() };
        let counts = counts();
        Uptime {
            up_seconds: Ok(up_ms / 1_000),
            processes: counts.map(|(processes, _)| processes),
            threads: counts.map(|(_, threads)| threads),
        }
    }

    /// The process and the thread count of `GetPerformanceInfo`.
    #[expect(unsafe_code, reason = "FFI: GetPerformanceInfo")]
    fn counts() -> Known<(u32, u32)> {
        let mut info = PERFORMANCE_INFORMATION::default();
        let size = u32::try_from(size_of::<PERFORMANCE_INFORMATION>()).or(Err(Unknown::Failed))?;
        // SAFETY: `info` is a valid, writable PERFORMANCE_INFORMATION of `size` bytes.
        if unsafe { GetPerformanceInfo(&raw mut info, size) } == 0 {
            return Err(Unknown::Failed);
        }
        Ok((info.ProcessCount, info.ThreadCount))
    }
}

#[cfg(target_os = "linux")]
mod native {
    use super::{linux, Uptime};
    use crate::{Known, Unknown};

    pub(super) fn read() -> Uptime {
        Uptime {
            up_seconds: read_file("/proc/uptime").and_then(|text| linux::up_seconds(&text)),
            processes: Err(Unknown::NotSupported),
            threads: read_file("/proc/loadavg").and_then(|text| linux::threads(&text)),
        }
    }

    fn read_file(path: &str) -> Known<String> {
        std::fs::read_to_string(path).or(Err(Unknown::Failed))
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::mem::MaybeUninit;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::Uptime;
    use crate::{Known, Unknown};

    pub(super) fn read() -> Uptime {
        Uptime {
            up_seconds: up_seconds(),
            processes: Err(Unknown::NotSupported),
            threads: Err(Unknown::NotSupported),
        }
    }

    /// The seconds since `kern.boottime`.
    #[expect(unsafe_code, reason = "FFI: sysctl")]
    fn up_seconds() -> Known<u64> {
        let mut name = [libc::CTL_KERN, libc::KERN_BOOTTIME];
        let mut boot = MaybeUninit::<libc::timeval>::zeroed();
        let mut len = size_of::<libc::timeval>();
        // SAFETY: `name` holds the two integers passed, `boot` holds `len`
        // writable bytes, and no new value is set.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                2,
                boot.as_mut_ptr().cast(),
                &raw mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 || len != size_of::<libc::timeval>() {
            return Err(Unknown::Failed);
        }
        // SAFETY: the kernel wrote the whole timeval, which is only integers.
        let boot = unsafe { boot.assume_init() };
        let boot = u64::try_from(boot.tv_sec).or(Err(Unknown::Failed))?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .or(Err(Unknown::Failed))?
            .as_secs();
        now.checked_sub(boot).ok_or(Unknown::Failed)
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod native {
    use super::Uptime;
    use crate::Unknown;

    pub(super) fn read() -> Uptime {
        Uptime {
            up_seconds: Err(Unknown::NotSupported),
            processes: Err(Unknown::NotSupported),
            threads: Err(Unknown::NotSupported),
        }
    }
}

#[cfg(test)]
mod tests;
