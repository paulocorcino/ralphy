//! The GPUs of Linux (ADR-0107 D5): NVIDIA through NVML, AMD from sysfs. An
//! Intel GPU is not shown: its busy share needs `CAP_PERFMON`. The sample
//! mapping and the sysfs reader are pure and compiled everywhere.

use std::io::ErrorKind;
use std::path::Path;
use std::str::FromStr;

use super::Gpu;
use crate::{Known, Unknown};

#[cfg(target_os = "linux")]
pub(super) use native::read;

/// The only places NVML is loaded from: absolute system paths, never a bare
/// name the loader would look up in `LD_LIBRARY_PATH` (ADR-0107 D5).
pub const NVML_PATHS: [&str; 4] = [
    "/usr/lib/x86_64-linux-gnu/libnvidia-ml.so.1",
    "/usr/lib64/libnvidia-ml.so.1",
    "/usr/lib/libnvidia-ml.so.1",
    "/usr/lib/wsl/lib/libnvidia-ml.so.1",
];

/// The PCI vendor id of AMD in sysfs.
const AMD: &str = "0x1002";

/// What NVML gives for one device.
#[derive(Debug, Clone, PartialEq)]
pub struct NvmlSample {
    pub name: Known<String>,
    /// The busy share in percent.
    pub busy: Known<u32>,
    /// The memory in use, in bytes.
    pub memory_used: Known<u64>,
    /// The memory of the device, in bytes.
    pub memory_total: Known<u64>,
}

/// The GPU of NVML device `index`.
pub fn nvml_gpu(index: u32, sample: NvmlSample) -> Gpu {
    Gpu {
        name: sample
            .name
            .ok()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("NVIDIA GPU {index}")),
        busy: sample.busy.map(share),
        memory_used: sample.memory_used,
        memory_total: sample.memory_total,
    }
}

/// The NVIDIA GPUs of `nvidia`, then the AMD cards under the sysfs root `sys`.
pub fn gpus(nvidia: &[NvmlSample], sys: &Path) -> Vec<Gpu> {
    let mut gpus: Vec<Gpu> = (0_u32..)
        .zip(nvidia)
        .map(|(index, sample)| nvml_gpu(index, sample.clone()))
        .collect();
    gpus.extend(amd_gpus(sys));
    gpus
}

/// Each `class/drm/card<n>/device` under `sys` whose vendor is AMD, in the order of `n`.
fn amd_gpus(sys: &Path) -> Vec<Gpu> {
    let Ok(entries) = std::fs::read_dir(sys.join("class/drm")) else {
        return Vec::new();
    };
    let mut cards: Vec<(u32, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let number = name.strip_prefix("card")?.parse().ok()?;
            Some((number, name))
        })
        .collect();
    cards.sort_unstable();
    cards
        .into_iter()
        .filter_map(|(_, card)| amd_gpu(&sys.join("class/drm").join(&card).join("device"), &card))
        .collect()
}

fn amd_gpu(device: &Path, card: &str) -> Option<Gpu> {
    let vendor = std::fs::read_to_string(device.join("vendor")).ok()?;
    (vendor.trim() == AMD).then(|| Gpu {
        name: format!("AMD GPU ({card})"),
        busy: number(&device.join("gpu_busy_percent")).map(share),
        memory_used: number(&device.join("mem_info_vram_used")),
        memory_total: number(&device.join("mem_info_vram_total")),
    })
}

/// A busy share in percent, at most 100.
fn share(percent: u32) -> f64 {
    f64::from(percent.min(100))
}

/// The number in the sysfs file at `path`; a value that does not parse is `Failed`.
fn number<T: FromStr>(path: &Path) -> Known<T> {
    let text = std::fs::read_to_string(path).map_err(|error| reason(error.kind()))?;
    text.trim().parse().map_err(|_unparsed| Unknown::Failed)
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

#[cfg(target_os = "linux")]
mod native {
    use std::ffi::OsStr;
    use std::path::Path;
    use std::sync::{Mutex, PoisonError};

    use nvml_wrapper::error::NvmlError;
    use nvml_wrapper::{Device, Nvml};

    use super::{NvmlSample, NVML_PATHS};
    use crate::gpu::Gpus;
    use crate::Unknown;

    /// The NVML handle, loaded at the first read that finds it and kept: its
    /// start costs about 46 ms. NVML is thread-safe; the lock only keeps one
    /// load at a time. `None` again after a failed read, so the next read loads it anew.
    static NVML: Mutex<Option<Nvml>> = Mutex::new(None);

    pub(in crate::gpu) fn read() -> Gpus {
        Gpus {
            gpus: super::gpus(&nvidia(), Path::new("/sys")),
            none_because: None,
        }
    }

    fn nvidia() -> Vec<NvmlSample> {
        let mut held = NVML.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_none() {
            *held = load();
        }
        let Some(nvml) = held.as_ref() else {
            return Vec::new();
        };
        if let Ok(count) = nvml.device_count() {
            return (0..count).map(|index| sample(nvml, index)).collect();
        }
        *held = None;
        Vec::new()
    }

    /// NVML from the first system path that has it. No library, or a start that
    /// fails (no driver), is no NVIDIA GPU, never an error (ADR-0107 D5).
    fn load() -> Option<Nvml> {
        NVML_PATHS
            .iter()
            .find_map(|path| Nvml::builder().lib_path(OsStr::new(path)).init().ok())
    }

    fn sample(nvml: &Nvml, index: u32) -> NvmlSample {
        match nvml.device_by_index(index) {
            Ok(device) => of(&device),
            Err(error) => {
                let reason = unknown(&error);
                NvmlSample {
                    name: Err(reason),
                    busy: Err(reason),
                    memory_used: Err(reason),
                    memory_total: Err(reason),
                }
            }
        }
    }

    fn of(device: &Device<'_>) -> NvmlSample {
        let memory = device.memory_info().map_err(|error| unknown(&error));
        NvmlSample {
            name: device.name().map_err(|error| unknown(&error)),
            busy: device
                .utilization_rates()
                .map(|rates| rates.gpu)
                .map_err(|error| unknown(&error)),
            memory_used: memory
                .as_ref()
                .map(|info| info.used)
                .map_err(|reason| *reason),
            memory_total: memory.map(|info| info.total),
        }
    }

    fn unknown(error: &NvmlError) -> Unknown {
        if matches!(error, NvmlError::NoPermission) {
            Unknown::NotAllowed
        } else if matches!(error, NvmlError::NotSupported) {
            Unknown::NotSupported
        } else {
            Unknown::Failed
        }
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
