//! The macOS process table: `proc_listallpids`, then `proc_pidinfo` per pid.
//! The native records become a plain [`RawTask`], whose conversion is pure,
//! so the tests run it on every platform. `proc_pidinfo` gives the task info
//! of this user's processes only; of another user's it gives the parent
//! (`proc_security_policy` in xnu `proc_info.c`).

use std::ffi::c_char;

use super::{ProcessEntry, StartTime};

/// What the native calls gave for one process.
pub(crate) struct RawTask {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    /// `None` when the system refuses the task info: another user's process.
    pub(crate) task: Option<RawTaskInfo>,
}

/// The task info of one process, in the units of `proc_taskallinfo`.
pub(crate) struct RawTaskInfo {
    pub(crate) name: Option<String>,
    pub(crate) start_s: u64,
    /// The microseconds of the start, after `start_s`.
    pub(crate) start_us: u64,
    /// User and system CPU time, in Mach ticks.
    pub(crate) cpu_ticks: u64,
    pub(crate) resident: u64,
}

/// The entry of `raw`. `timebase` turns Mach ticks into nanoseconds; CPU
/// time is unknown without it. macOS gives no commit charge per process.
pub(crate) fn entry_from_raw(raw: RawTask, timebase: Option<(u32, u32)>) -> ProcessEntry {
    let mut entry = ProcessEntry {
        pid: raw.pid,
        parent: Some(raw.parent),
        start: None,
        name: None,
        cpu_ms: None,
        memory: None,
        commit: None,
        io: None,
    };
    if let Some(task) = raw.task {
        entry.start = start_of(task.start_s, task.start_us);
        entry.cpu_ms = timebase.and_then(|base| ticks_to_ms(task.cpu_ticks, base));
        entry.memory = Some(task.resident);
        entry.name = task.name;
    }
    entry
}

/// The start time of a process that started `seconds` and `micros` after the epoch.
pub(crate) fn start_of(seconds: u64, micros: u64) -> Option<StartTime> {
    let micros = seconds.checked_mul(1_000_000)?.checked_add(micros)?;
    Some(StartTime::from_stored(micros))
}

/// CPU time in Mach ticks turned to milliseconds. A tick is 1 ns on Intel
/// and 125/3 ns on Apple silicon, so the timebase is read, not assumed.
pub(crate) fn ticks_to_ms(ticks: u64, (multiplier, divisor): (u32, u32)) -> Option<u64> {
    let nanos = (u128::from(ticks) * u128::from(multiplier)).checked_div(u128::from(divisor))?;
    u64::try_from(nanos / 1_000_000).ok()
}

/// The text of a C name field: its bytes before the first NUL.
pub(crate) fn name_of(field: &[c_char]) -> Option<String> {
    let bytes: Vec<u8> = field
        .iter()
        .map(|&c| u8::from_ne_bytes(c.to_ne_bytes()))
        .take_while(|&b| b != 0)
        .collect();
    (!bytes.is_empty()).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// The pids `proc_listpids` wrote in the first `filled` bytes of `buf`,
/// without the empty slots it leaves.
pub(crate) fn listed_pids(buf: &[i32], filled: usize) -> Vec<u32> {
    buf.iter()
        .take(filled / size_of::<i32>())
        .filter_map(|&pid| u32::try_from(pid).ok())
        .filter(|&pid| pid > 0)
        .collect()
}

#[cfg(target_os = "macos")]
pub(crate) use native::{pid_info, start_time, table, task_entry, user_pids};

#[cfg(target_os = "macos")]
mod native {
    use std::io;
    use std::sync::OnceLock;

    use super::{entry_from_raw, listed_pids, name_of, start_of, RawTask, RawTaskInfo};
    use crate::process::{ProcessEntry, StartTime};

    /// A record `proc_pidinfo` fills, with the flavor that asks for it.
    pub(crate) trait Flavor: Sized {
        const FLAVOR: libc::c_int;
    }

    impl Flavor for libc::proc_bsdinfo {
        const FLAVOR: libc::c_int = libc::PROC_PIDTBSDINFO;
    }

    impl Flavor for libc::proc_bsdshortinfo {
        const FLAVOR: libc::c_int = libc::PROC_PIDT_SHORTBSDINFO;
    }

    impl Flavor for libc::proc_taskallinfo {
        const FLAVOR: libc::c_int = libc::PROC_PIDTASKALLINFO;
    }

    /// The record `T` of `pid`, or `None` when the process has ended or the
    /// system refuses it.
    #[expect(unsafe_code, reason = "FFI: libc::proc_pidinfo")]
    pub(crate) fn pid_info<T: Flavor>(pid: u32) -> Option<T> {
        let mut info = std::mem::MaybeUninit::<T>::zeroed();
        let size = i32::try_from(size_of::<T>()).ok()?;
        // SAFETY: `info` holds `size` writable bytes, the size passed.
        let written = unsafe {
            libc::proc_pidinfo(
                pid.cast_signed(),
                T::FLAVOR,
                0,
                info.as_mut_ptr().cast(),
                size,
            )
        };
        if written != size {
            return None;
        }
        // SAFETY: proc_pidinfo filled all `size` bytes, and each `Flavor` is a
        // plain C struct of integers, valid for any bytes.
        Some(unsafe { info.assume_init() })
    }

    /// Every process of the system, read in one pass.
    pub(crate) fn table() -> io::Result<Vec<ProcessEntry>> {
        let timebase = timebase();
        Ok(all_pids()?
            .into_iter()
            .filter_map(raw_task)
            .map(|raw| entry_from_raw(raw, timebase))
            .collect())
    }

    /// The entry of `pid` when its task info can be read: this user's process.
    pub(crate) fn task_entry(pid: u32) -> Option<ProcessEntry> {
        let info = pid_info::<libc::proc_taskallinfo>(pid)?;
        let raw = RawTask {
            pid,
            parent: info.pbsd.pbi_ppid,
            task: Some(task_of(&info)),
        };
        Some(entry_from_raw(raw, timebase()))
    }

    /// When `pid` started, or `None` when it cannot be read.
    pub(crate) fn start_time(pid: u32) -> Option<StartTime> {
        let info = pid_info::<libc::proc_bsdinfo>(pid)?;
        start_of(info.pbi_start_tvsec, info.pbi_start_tvusec)
    }

    /// `pid` as the calls gave it, or `None` when it has ended.
    fn raw_task(pid: u32) -> Option<RawTask> {
        if let Some(info) = pid_info::<libc::proc_taskallinfo>(pid) {
            return Some(RawTask {
                pid,
                parent: info.pbsd.pbi_ppid,
                task: Some(task_of(&info)),
            });
        }
        let short = pid_info::<libc::proc_bsdshortinfo>(pid)?;
        Some(RawTask {
            pid,
            parent: short.pbsi_ppid,
            task: None,
        })
    }

    fn task_of(info: &libc::proc_taskallinfo) -> RawTaskInfo {
        let (bsd, task) = (&info.pbsd, &info.ptinfo);
        RawTaskInfo {
            name: name_of(&bsd.pbi_name).or_else(|| name_of(&bsd.pbi_comm)),
            start_s: bsd.pbi_start_tvsec,
            start_us: bsd.pbi_start_tvusec,
            cpu_ticks: task.pti_total_user.saturating_add(task.pti_total_system),
            resident: task.pti_resident_size,
        }
    }

    /// The slots a pid-list call filled, growing the buffer while it comes back full.
    /// `call` gets a buffer and its size in bytes and returns what the call
    /// returned; `per_slot` is how much of that return one pid is.
    fn list_pids(
        per_slot: usize,
        mut call: impl FnMut(*mut libc::c_void, libc::c_int) -> libc::c_int,
    ) -> io::Result<Vec<libc::pid_t>> {
        let mut capacity = 1024;
        loop {
            let mut buf: Vec<libc::pid_t> = vec![0; capacity];
            let bytes = libc::c_int::try_from(capacity * size_of::<libc::pid_t>())
                .map_err(io::Error::other)?;
            let Ok(filled) = usize::try_from(call(buf.as_mut_ptr().cast(), bytes)) else {
                return Err(io::Error::last_os_error());
            };
            let slots = filled / per_slot;
            if slots < capacity {
                buf.truncate(slots);
                return Ok(buf);
            }
            capacity *= 4;
        }
    }

    /// Every pid of the system, from `proc_listallpids`, which returns a count.
    #[expect(unsafe_code, reason = "FFI: libc::proc_listallpids")]
    fn all_pids() -> io::Result<Vec<u32>> {
        // SAFETY: `list_pids` passes a buffer with `bytes` writable bytes; the call
        // writes pids only there.
        let pids = list_pids(1, |buf, bytes| unsafe {
            libc::proc_listallpids(buf, bytes)
        })?;
        Ok(pids
            .into_iter()
            .filter_map(|pid| u32::try_from(pid).ok())
            .collect())
    }

    /// The pids of the processes that run as `uid`, from
    /// `proc_listpids(PROC_UID_ONLY)`, which returns bytes: cheaper than [`table`] for one user.
    #[expect(unsafe_code, reason = "FFI: libc::proc_listpids")]
    pub(crate) fn user_pids(uid: libc::uid_t) -> io::Result<Vec<u32>> {
        // libproc.h; the libc crate does not export it.
        const PROC_UID_ONLY: u32 = 4;
        let per_slot = size_of::<libc::pid_t>();
        // SAFETY: `list_pids` passes a buffer with `bytes` writable bytes; the call
        // writes pids only there.
        let pids = list_pids(per_slot, |buf, bytes| unsafe {
            libc::proc_listpids(PROC_UID_ONLY, uid, buf, bytes)
        })?;
        Ok(listed_pids(&pids, pids.len() * per_slot))
    }

    /// The Mach timebase: nanoseconds a tick, as a multiplier and a divisor.
    #[expect(unsafe_code, reason = "FFI: mach_timebase_info")]
    #[expect(
        deprecated,
        reason = "libc points to the mach2 crate, which Ralphy does not use"
    )]
    fn timebase() -> Option<(u32, u32)> {
        static TIMEBASE: OnceLock<Option<(u32, u32)>> = OnceLock::new();
        *TIMEBASE.get_or_init(|| {
            // `mach_timebase_info` is a C struct of two u32: multiplier, then divisor.
            let mut info = [0u32; 2];
            // SAFETY: `info` has the size and alignment of the struct, and is writable.
            let status = unsafe { libc::mach_timebase_info(info.as_mut_ptr().cast()) };
            let [multiplier, divisor] = info;
            (status == 0 && divisor > 0).then_some((multiplier, divisor))
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::process::macos::ticks_to_ms;

        #[test]
        fn cpu_ticks_become_milliseconds_with_the_timebase() {
            // A Mach tick is 1 ns on Intel and 125/3 ns on Apple silicon.
            let expected = if cfg!(target_arch = "aarch64") {
                (125, 3)
            } else {
                (1, 1)
            };
            assert_eq!(timebase(), Some(expected));
            let ms = u64::from(3_000 * expected.0 / expected.1);
            assert_eq!(ticks_to_ms(3_000_000_000, expected), Some(ms));
        }
    }
}
