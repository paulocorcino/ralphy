//! The native calls, one file per system. Each turns the system's answer
//! into plain numbers and leaves the rule to `parse`.

#[cfg(target_os = "macos")]
pub(crate) mod iokit;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub(crate) use linux::{cpu, describe, memory, processor};
#[cfg(target_os = "macos")]
pub(crate) use macos::{cpu, describe, memory, processor};
#[cfg(windows)]
pub(crate) use windows::{cpu, describe, memory, processor};

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod other {
    use crate::{CpuSample, Known, Machine, Memory, Unknown};

    pub(crate) fn cpu() -> Known<CpuSample> {
        Err(Unknown::NotSupported)
    }

    pub(crate) fn memory() -> Known<Memory> {
        Err(Unknown::NotSupported)
    }

    pub(crate) fn processor() -> (Known<String>, Known<u32>) {
        (Err(Unknown::NotSupported), Err(Unknown::NotSupported))
    }

    pub(crate) fn describe() -> Machine {
        Machine {
            logical_cpus: Err(Unknown::NotSupported),
            memory_total: Err(Unknown::NotSupported),
        }
    }
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(crate) use other::{cpu, describe, memory, processor};
