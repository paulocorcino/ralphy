//! The facts of one process, read from the operating system by its pid. A pid
//! read here is data: nothing in this module acts on the process.

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
use std::collections::HashMap;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
use super::ProcessFacts;

#[cfg(target_os = "linux")]
pub use linux::{parents, process_facts};
#[cfg(target_os = "macos")]
pub use macos::{parents, process_facts};
#[cfg(windows)]
pub use windows::{parents, process_facts};

#[cfg(target_os = "macos")]
mod macos;

/// The facts of `pid`; unknown on this platform.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn process_facts(pid: u32) -> ProcessFacts {
    ProcessFacts::unknown(pid)
}

/// The parent of each of `pids`; unknown on this platform.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn parents(_pids: &[u32]) -> HashMap<u32, u32> {
    HashMap::new()
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::{BTreeMap, HashMap};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    use crate::container::stat::ProcStat;
    use crate::container::stat::{boot_time_s, parse_stat, start_ms, ticks_to_ms, vm_rss_bytes};
    use crate::process::{clock_ticks, ProcessFacts, StartTime};

    /// The facts of `pid` from `/proc`: every one `None` when the process has ended.
    /// Commit is unknown: Linux has no per-process commit charge.
    pub fn process_facts(pid: u32) -> ProcessFacts {
        let dir = proc_dir(pid);
        let Some(stat) = stat_of(&dir) else {
            return ProcessFacts::unknown(pid);
        };
        let per_s = clock_ticks();
        ProcessFacts {
            pid,
            created: per_s.and_then(|t| created(pid, stat.start_ticks, t)),
            start: Some(StartTime::from_stored(stat.start_ticks)),
            exe: fs::read_link(dir.join("exe")).ok(),
            parent: Some(stat.parent),
            memory: read(&dir.join("status")).as_deref().and_then(vm_rss_bytes),
            commit: None,
            cpu_ms: per_s.and_then(|t| ticks_to_ms(stat.cpu_ticks, t)),
        }
    }

    /// The parent of each of `pids` that is still alive.
    pub fn parents(pids: &[u32]) -> HashMap<u32, u32> {
        pids.iter()
            .filter_map(|&pid| Some((pid, stat_of(&proc_dir(pid))?.parent)))
            .collect()
    }

    fn proc_dir(pid: u32) -> PathBuf {
        Path::new("/proc").join(pid.to_string())
    }

    fn stat_of(dir: &Path) -> Option<ProcStat> {
        parse_stat(&read(&dir.join("stat"))?)
    }

    /// The creation time of the process `pid` that started at `start_ticks`,
    /// fixed at its first read. The `btime` of `/proc/stat` moves with the
    /// wall clock (measured on WSL2 6.18: +3 s every 33 s), so a second read
    /// would give the same process another creation time, so another identity.
    fn created(pid: u32, start_ticks: u64, per_s: u64) -> Option<u64> {
        static SEEN: Mutex<Seen> = Mutex::new(Seen::new());
        let key = (pid, start_ticks);
        let lock = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ms) = lock().get(key) {
            return Some(ms);
        }
        let boot = read(Path::new("/proc/stat"))
            .as_deref()
            .and_then(boot_time_s)?;
        let ms = start_ms(start_ticks, boot, per_s)?;
        Some(lock().keep(key, ms, |pid, ticks| {
            stat_of(&proc_dir(pid)).is_some_and(|stat| stat.start_ticks == ticks)
        }))
    }

    /// The processes remembered before the first pass that forgets the ended ones.
    pub(super) const SEEN_KEPT: usize = 4096;

    /// The creation time of each process read, by pid and start ticks.
    pub(super) struct Seen {
        times: BTreeMap<(u32, u64), u64>,
        /// The size at which the next pass forgets the ended processes: twice
        /// the size the last pass left, so each pass costs one read per entry
        /// for as many new entries.
        prune_at: usize,
    }

    impl Seen {
        pub(super) const fn new() -> Self {
            Self {
                times: BTreeMap::new(),
                prune_at: SEEN_KEPT,
            }
        }

        pub(super) fn get(&self, key: (u32, u64)) -> Option<u64> {
            self.times.get(&key).copied()
        }

        /// Keeps `ms` for `key` unless a value is kept already, and returns the
        /// kept one. `live` tells whether a pid still has those start ticks.
        pub(super) fn keep(
            &mut self,
            key: (u32, u64),
            ms: u64,
            live: impl Fn(u32, u64) -> bool,
        ) -> u64 {
            if self.times.len() >= self.prune_at {
                self.times.retain(|&(pid, ticks), _| live(pid, ticks));
                self.prune_at = SEEN_KEPT.max(self.times.len() * 2);
            }
            *self.times.entry(key).or_insert(ms)
        }

        #[cfg(test)]
        pub(super) fn len(&self) -> usize {
            self.times.len()
        }
    }

    fn read(path: &Path) -> Option<String> {
        fs::read_to_string(path).ok()
    }
}

#[cfg(windows)]
mod windows {
    use std::collections::HashMap;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::PathBuf;

    use windows_sys::Win32::Foundation::{FILETIME, STILL_ACTIVE};
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use crate::process::{self, ProcessFacts, StartTime};

    /// 100-nanosecond intervals in one millisecond, the unit of a `FILETIME`.
    const TICKS_PER_MS: u64 = 10_000;

    /// The facts of `pid`: every one `None` when the process has ended or cannot be opened.
    pub fn process_facts(pid: u32) -> ProcessFacts {
        let Some(process) = open_live(pid) else {
            return ProcessFacts::unknown(pid);
        };
        let (start, cpu_ms) = times(&process).unzip();
        let (memory, commit) = memory(&process).unzip();
        ProcessFacts {
            pid,
            created: start.and_then(StartTime::unix_ms),
            start,
            exe: exe(&process),
            parent: None,
            memory,
            commit,
            cpu_ms,
        }
    }

    /// A query handle on `pid`, only while the process runs.
    #[expect(unsafe_code, reason = "FFI: OpenProcess and GetExitCodeProcess")]
    fn open_live(pid: u32) -> Option<OwnedHandle> {
        // SAFETY: a non-null handle from OpenProcess is owned by nobody else, so
        // OwnedHandle closes it once.
        let process = unsafe {
            let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if raw.is_null() {
                return None;
            }
            OwnedHandle::from_raw_handle(raw)
        };
        let mut code: u32 = 0;
        // SAFETY: the handle is open and `code` is a valid out pointer.
        let ok = unsafe { GetExitCodeProcess(process.as_raw_handle(), &raw mut code) };
        (ok != 0 && code == STILL_ACTIVE.cast_unsigned()).then_some(process)
    }

    /// The start time, and the CPU time in milliseconds.
    #[expect(unsafe_code, reason = "FFI: GetProcessTimes")]
    fn times(process: &OwnedHandle) -> Option<(StartTime, u64)> {
        let mut t = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut t;
        // SAFETY: the handle is open and the four FILETIMEs are valid out pointers.
        let ok = unsafe { GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) };
        if ok == 0 {
            return None;
        }
        let start = StartTime::from_stored(ticks(t[0]));
        Some((start, (ticks(t[2]) + ticks(t[3])) / TICKS_PER_MS))
    }

    fn ticks(time: FILETIME) -> u64 {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    }

    /// The working set and the private committed bytes.
    #[expect(unsafe_code, reason = "FFI: K32GetProcessMemoryInfo")]
    fn memory(process: &OwnedHandle) -> Option<(u64, u64)> {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS_EX>()).ok()?,
            ..Default::default()
        };
        // SAFETY: the handle is open; `counters` is writable and `cb` gives its
        // size, which the API reads to know it may write the extended form.
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                process.as_raw_handle(),
                std::ptr::from_mut(&mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            )
        };
        if ok == 0 {
            return None;
        }
        let working_set = u64::try_from(counters.WorkingSetSize).ok()?;
        Some((working_set, u64::try_from(counters.PrivateUsage).ok()?))
    }

    #[expect(unsafe_code, reason = "FFI: QueryFullProcessImageNameW")]
    fn exe(process: &OwnedHandle) -> Option<PathBuf> {
        let mut buf = vec![0u16; 32_768];
        let mut len = u32::try_from(buf.len()).ok()?;
        // SAFETY: the handle is open; `buf` holds `len` writable UTF-16 units.
        let ok = unsafe {
            QueryFullProcessImageNameW(process.as_raw_handle(), 0, buf.as_mut_ptr(), &raw mut len)
        };
        if ok == 0 {
            return None;
        }
        buf.truncate(usize::try_from(len).ok()?);
        Some(PathBuf::from(String::from_utf16_lossy(&buf)))
    }

    /// The parent of each of `pids` that the process table lists; empty when
    /// the table cannot be read.
    pub fn parents(pids: &[u32]) -> HashMap<u32, u32> {
        let table = match process::table() {
            Ok(table) => table,
            Err(e) => {
                tracing::debug!("the process table was not read: {e}");
                return HashMap::new();
            }
        };
        table
            .into_iter()
            .filter(|entry| pids.contains(&entry.pid))
            .filter_map(|entry| Some((entry.pid, entry.parent?)))
            .collect()
    }
}

#[cfg(test)]
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn a_creation_time_is_kept_from_the_first_read() {
        let mut seen = linux::Seen::new();
        let first = seen.keep((7, 100), 1_000, |_, _| true);
        let again = seen.keep((7, 100), 4_000, |_, _| true);
        let other = seen.keep((7, 200), 9_000, |_, _| true);
        assert_eq!((first, again, other), (1_000, 1_000, 9_000));
        assert_eq!(seen.get((7, 100)), Some(1_000));
    }

    /// A record holding `linux::SEEN_KEPT` processes, all of them live.
    #[cfg(target_os = "linux")]
    fn full_record() -> (linux::Seen, u32) {
        let mut seen = linux::Seen::new();
        let full = u32::try_from(linux::SEEN_KEPT).expect("a small number");
        for pid in 0..full {
            seen.keep((pid, 1), 1, |_, _| true);
        }
        (seen, full)
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_full_record_forgets_the_ended_processes() {
        let (mut seen, full) = full_record();
        seen.keep((full, 1), 2, |pid, _| pid < 10);
        assert_eq!(seen.len(), 11, "only the live ten and the new one stay");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_record_of_live_processes_is_not_read_again_at_each_new_one() {
        let (mut seen, full) = full_record();
        let reads = std::cell::Cell::new(0);
        let live = |_, _| {
            reads.set(reads.get() + 1);
            true
        };
        for pid in full..full + 100 {
            seen.keep((pid, 1), 2, live);
        }
        assert_eq!(
            reads.get(),
            linux::SEEN_KEPT,
            "one pass, not one per new process"
        );
    }

    #[test]
    fn parents_names_the_parent_of_this_process() {
        let me = std::process::id();
        let found = parents(&[me]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found.get(&me).is_some_and(|&parent| parent != me),
            "{found:?}"
        );
    }
}
