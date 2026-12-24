//! The memory of the machine, in bytes, and the system's own signal that
//! memory runs short (ADR-0107 D9).

use crate::Known;
#[cfg(not(any(windows, target_os = "macos")))]
use crate::Unknown;

/// Used and total physical memory, and the parts only some systems have:
/// commit (used, limit) on Windows, swap (used, total) on Linux and macOS.
/// `None` is a part this system does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub used: u64,
    pub total: u64,
    pub commit: Option<(u64, u64)>,
    pub swap: Option<(u64, u64)>,
}

/// The system's own signal of memory pressure: the low-memory notification
/// on Windows (set is `Warn`), `kern.memorystatus_vm_pressure_level` on macOS.
/// Linux has none: PSI is not an input (ADR-0083 D10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressure {
    Normal,
    Warn,
    Critical,
}

impl Pressure {
    /// The `NOTE_MEMORYSTATUS_PRESSURE_*` value of
    /// `kern.memorystatus_vm_pressure_level` (xnu `kern_memorystatus_notify.c`).
    pub fn from_macos_level(level: i32) -> Option<Self> {
        match level {
            1 => Some(Self::Normal),
            2 => Some(Self::Warn),
            4 => Some(Self::Critical),
            _ => None,
        }
    }
}

/// The pressure signal of this system, read now.
pub fn pressure() -> Known<Pressure> {
    native::pressure()
}

#[cfg(windows)]
mod native {
    use std::sync::OnceLock;

    use windows_sys::Win32::System::Memory::{
        CreateMemoryResourceNotification, LowMemoryResourceNotification,
        QueryMemoryResourceNotification,
    };

    use super::Pressure;
    use crate::{Known, Unknown};

    /// The low-memory notification handle, created once and kept for the
    /// life of the process. Stored as an address: a raw handle is not `Sync`.
    #[expect(unsafe_code, reason = "FFI: CreateMemoryResourceNotification")]
    fn low_memory() -> Option<usize> {
        static HANDLE: OnceLock<Option<usize>> = OnceLock::new();
        *HANDLE.get_or_init(|| {
            // SAFETY: the call takes a plain value and returns a handle or null.
            let handle = unsafe { CreateMemoryResourceNotification(LowMemoryResourceNotification) };
            (!handle.is_null()).then(|| handle.addr())
        })
    }

    #[expect(unsafe_code, reason = "FFI: QueryMemoryResourceNotification")]
    pub(super) fn pressure() -> Known<Pressure> {
        let handle = low_memory().ok_or(Unknown::Failed)?;
        let mut low = 0;
        // SAFETY: `handle` is the live notification handle, never closed, and
        // `low` is a valid, writable BOOL.
        let ok = unsafe {
            QueryMemoryResourceNotification(std::ptr::without_provenance_mut(handle), &raw mut low)
        };
        match (ok, low) {
            (0, _) => Err(Unknown::Failed),
            (_, 0) => Ok(Pressure::Normal),
            _ => Ok(Pressure::Warn),
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::mem::MaybeUninit;

    use super::Pressure;
    use crate::{Known, Unknown};

    #[expect(unsafe_code, reason = "FFI: sysctlbyname")]
    pub(super) fn pressure() -> Known<Pressure> {
        let mut level = MaybeUninit::<i32>::zeroed();
        let mut len = size_of::<i32>();
        // SAFETY: `level` holds `len` writable bytes, the size passed; no new value is set.
        let status = unsafe {
            libc::sysctlbyname(
                c"kern.memorystatus_vm_pressure_level".as_ptr(),
                level.as_mut_ptr().cast(),
                &raw mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 || len != size_of::<i32>() {
            return Err(Unknown::Failed);
        }
        // SAFETY: the kernel wrote all the bytes of the int.
        let level = unsafe { level.assume_init() };
        Pressure::from_macos_level(level).ok_or(Unknown::Failed)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    use super::{Known, Pressure, Unknown};

    pub(super) fn pressure() -> Known<Pressure> {
        Err(Unknown::NotSupported)
    }
}
