//! The GPUs of the machine: how busy each one is and its memory (ADR-0107 D5).
//! Each system has its own reader; a system Ralphy does not read gives no GPU
//! and says why.

use crate::Known;

/// One GPU at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    pub name: String,
    /// The busy share in percent, at most 100.
    pub busy: Known<f64>,
    /// The memory in use, in bytes.
    pub memory_used: Known<u64>,
    /// The memory of the GPU, in bytes.
    pub memory_total: Known<u64>,
}

/// Why a reading holds no GPU. The daemon maps each reason to the text a person reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoGpu {
    /// Ralphy does not read the GPUs of this system yet.
    NotReadYet,
}

/// The GPUs of one reading. An empty list has its reason in `none_because`.
#[derive(Debug, Clone, PartialEq)]
pub struct Gpus {
    pub gpus: Vec<Gpu>,
    pub none_because: Option<NoGpu>,
}

impl Gpus {
    /// A reading with no GPU, for `reason`.
    pub fn none(reason: NoGpu) -> Self {
        Self {
            gpus: Vec::new(),
            none_because: Some(reason),
        }
    }
}

/// A busy share in percent, at most 100.
fn share(percent: u64) -> f64 {
    f64::from(u8::try_from(percent.min(100)).unwrap_or(100))
}

/// The GPUs of this machine, read now.
pub fn read() -> Gpus {
    native::read()
}

pub mod windows;
#[cfg(windows)]
use windows as native;

pub mod linux;
#[cfg(target_os = "linux")]
use linux as native;

pub mod macos;
#[cfg(target_os = "macos")]
use macos as native;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod native {
    use super::{Gpus, NoGpu};

    pub(super) fn read() -> Gpus {
        Gpus::none(NoGpu::NotReadYet)
    }
}
