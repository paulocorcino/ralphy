//! The facts of a process on macOS, from `proc_pidinfo`. A process of another
//! user, or one that has ended, gives unknown facts.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::process::{ProcessFacts, StartTime};

/// The facts of `pid`: every one `None` when the process has ended.
/// Commit is unknown: macOS has no private commit charge per process.
pub fn process_facts(pid: u32) -> ProcessFacts {
    let Some(info) = task_all_info(pid) else {
        return ProcessFacts::unknown(pid);
    };
    let (bsd, task) = (info.pbsd, info.ptinfo);
    ProcessFacts {
        pid,
        created: bsd
            .pbi_start_tvsec
            .checked_mul(1000)
            .and_then(|ms| ms.checked_add(bsd.pbi_start_tvusec / 1000)),
        start: bsd
            .pbi_start_tvsec
            .checked_mul(1_000_000)
            .and_then(|us| us.checked_add(bsd.pbi_start_tvusec))
            .map(StartTime::from_stored),
        exe: crate::pid::exe_of_pid(pid),
        parent: Some(bsd.pbi_ppid),
        memory: Some(task.pti_resident_size),
        commit: None,
        cpu_ms: task
            .pti_total_user
            .checked_add(task.pti_total_system)
            .and_then(ticks_to_ms),
    }
}

/// The parent of each of `pids` that is still alive.
pub fn parents(pids: &[u32]) -> HashMap<u32, u32> {
    pids.iter()
        .filter_map(|&pid| Some((pid, task_all_info(pid)?.pbsd.pbi_ppid)))
        .collect()
}

#[expect(unsafe_code, reason = "FFI: libc::proc_pidinfo")]
fn task_all_info(pid: u32) -> Option<libc::proc_taskallinfo> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskallinfo>::zeroed();
    let size = i32::try_from(size_of::<libc::proc_taskallinfo>()).ok()?;
    // SAFETY: `info` holds `size` writable bytes, the size passed.
    let written = unsafe {
        libc::proc_pidinfo(
            pid.cast_signed(),
            libc::PROC_PIDTASKALLINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: proc_pidinfo filled all `size` bytes.
    Some(unsafe { info.assume_init() })
}

/// CPU time in Mach ticks turned to milliseconds. A tick is 1 ns on Intel
/// and 125/3 ns on Apple silicon, so the timebase is read, not assumed.
fn ticks_to_ms(ticks: u64) -> Option<u64> {
    let (multiplier, divisor) = timebase()?;
    let nanos = u128::from(ticks) * u128::from(multiplier) / u128::from(divisor);
    u64::try_from(nanos / 1_000_000).ok()
}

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

    #[test]
    fn the_facts_of_this_process_are_known_and_a_dead_ones_are_not() {
        let me = process_facts(std::process::id());
        let exe = std::env::current_exe().expect("current_exe");
        // The kernel names the real path: `/tmp` is a link to `/private/tmp`.
        assert_eq!(
            me.exe,
            Some(std::fs::canonicalize(exe).expect("canonical path"))
        );
        assert_eq!(me.parent, Some(std::os::unix::process::parent_id()));
        assert!(me.memory.is_some_and(|bytes| bytes > 1 << 20), "{me:?}");
        assert!(me.cpu_ms.is_some(), "{me:?}");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_millis();
        let created = u128::from(me.created.expect("a creation time"));
        assert!(created <= now_ms && now_ms - created < 3_600_000, "{me:?}");

        let mut child = std::process::Command::new("true")
            .spawn()
            .expect("spawn true");
        let pid = child.id();
        child.wait().expect("wait for true");
        assert_eq!(process_facts(pid), ProcessFacts::unknown(pid));
    }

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
        assert_eq!(ticks_to_ms(3_000_000_000), Some(ms));
    }
}
