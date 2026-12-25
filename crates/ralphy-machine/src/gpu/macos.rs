//! The GPUs of macOS (ADR-0107 D5): the `PerformanceStatistics` of each
//! `IOAccelerator` service in the `IOKit` registry. The keys are not
//! documented by Apple; the mapping is pure and compiled everywhere.

use super::{share, Gpu};
use crate::{Known, Unknown};

#[cfg(target_os = "macos")]
pub(super) use native::read;

/// The busy share in percent.
pub const BUSY: &str = "Device Utilization %";
/// The busy share where `BUSY` is missing.
pub const BUSY_FALLBACK: &str = "GPU Activity(%)";
/// The memory in use in bytes, as an Intel or AMD accelerator names it.
pub const MEMORY_USED: &str = "inUseSysMemoryBytes";
/// The memory in use in bytes, as an Apple accelerator names it.
pub const MEMORY_USED_APPLE: &str = "In use system memory";

/// The GPU of one accelerator, from its statistics. The registry gives only the
/// class of its driver, not the name of the card, so the name is `GPU`.
/// A key that is missing is unknown, never 0.
pub fn gpu(statistic: impl Fn(&str) -> Option<u64>) -> Gpu {
    let busy = statistic(BUSY).or_else(|| statistic(BUSY_FALLBACK));
    let memory_used = statistic(MEMORY_USED).or_else(|| statistic(MEMORY_USED_APPLE));
    Gpu {
        name: "GPU".to_owned(),
        busy: known(busy).map(share),
        memory_used: known(memory_used),
        memory_total: Err(Unknown::NotSupported),
    }
}

fn known(value: Option<u64>) -> Known<u64> {
    value.ok_or(Unknown::NotSupported)
}

#[cfg(target_os = "macos")]
mod native {
    use objc2_core_foundation::{CFDictionary, CFNumber};

    use crate::gpu::Gpus;
    use crate::sys::iokit::{dictionary, matching, value};

    /// Each accelerator that has statistics. No accelerator, or a registry
    /// that cannot be read, is no GPU.
    pub(in crate::gpu) fn read() -> Gpus {
        let mut gpus = Vec::new();
        if let Ok(accelerators) = matching(c"IOAccelerator") {
            while let Some(accelerator) = accelerators.next() {
                let Some(statistics) = dictionary(&accelerator, "PerformanceStatistics") else {
                    continue;
                };
                gpus.push(super::gpu(|key| statistic(&statistics, key)));
            }
        }
        Gpus {
            gpus,
            none_because: None,
        }
    }

    /// A statistic as the unsigned number `IOKit` holds; a `CFNumber` gives it
    /// as signed, so a value above `i64::MAX` comes back negative.
    fn statistic(statistics: &CFDictionary, key: &str) -> Option<u64> {
        let number = value::<CFNumber>(statistics, key)?;
        number.as_i64().map(i64::cast_unsigned)
    }
}

#[cfg(test)]
#[path = "macos_tests.rs"]
mod tests;
