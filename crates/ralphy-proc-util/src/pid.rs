//! Is a pid a living process, and which program is it running? One syscall per
//! platform, injectable at every call site so tests never need a second process.
//!
//! Shared by the run lock's stale-pid classifier (`ralphy-cli::runlock`) and
//! the run-snapshot reader's orphan sweep (ADR-0047 §7/§10) — one classifier,
//! not two.
//!
//! [`exe_of_pid`] exists because liveness is not identity: a pid recorded before
//! a crash or a reboot is very likely alive again as something else, and a
//! caller about to end a process tree needs to know it is ending the right one
//! (ADR-0056 §8).

/// Production liveness predicate.
#[cfg(unix)]
#[expect(unsafe_code, reason = "FFI: libc::kill with signal 0")]
pub fn pid_is_alive(pid: u32) -> bool {
    // Signal 0 probes without sending: 0 = alive, EPERM = alive but not ours.
    // SAFETY: kill(2) takes plain integers and touches no memory.
    let r = unsafe { libc::kill(pid.cast_signed(), 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// SIGKILL one process. Call it only on a pid proven live and proven to be the
/// program meant: a pid that was already reaped may name another process now.
/// [`crate::kill_tree_by_pid`] signals the process group, and a process that
/// does not lead its own group is not reached by that.
#[cfg(unix)]
#[expect(unsafe_code, reason = "FFI: libc::kill on one pid")]
pub fn kill_pid(pid: u32) {
    // `kill(0, ...)` and `kill(-1, ...)` would reach a group or every process.
    if pid > 1 {
        // SAFETY: kill(2) takes plain integers and touches no memory.
        unsafe { libc::kill(pid.cast_signed(), libc::SIGKILL) };
    }
}

/// Production liveness predicate.
#[cfg(windows)]
#[expect(unsafe_code, reason = "FFI: OpenProcess and GetExitCodeProcess")]
pub fn pid_is_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: the handle is checked for null before use and closed once;
    // `code` is a valid out pointer.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            // A process we can see but not open is still a live process —
            // conservative: never take over a lock we can't inspect.
            return std::io::Error::last_os_error().raw_os_error()
                == Some(ERROR_ACCESS_DENIED.cast_signed());
        }
        // An exited process can still be opened while a handle to it is held
        // elsewhere; STILL_ACTIVE separates the two.
        let mut code: u32 = 0;
        let alive =
            GetExitCodeProcess(handle, &raw mut code) != 0 && code == STILL_ACTIVE.cast_unsigned();
        CloseHandle(handle);
        alive
    }
}

/// The executable a live pid is running, when the platform will say.
///
/// `None` means "cannot tell" — the process is gone, or the OS refused, or this
/// target has no cheap way to ask. A caller deciding whether to end a process
/// must treat `None` as "not proven mine", never as a match.
#[cfg(target_os = "linux")]
pub fn exe_of_pid(pid: u32) -> Option<std::path::PathBuf> {
    // `/proc/<pid>/exe` is the kernel's own answer and follows renames, so a
    // comparison against a recorded path is only meaningful up to a rename —
    // which is exactly the property the caller wants: same file, whatever it is
    // called now.
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// The executable a live pid is running, when the platform will say.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::proc_pidpath")]
pub fn exe_of_pid(pid: u32) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;

    // PROC_PIDPATHINFO_MAXSIZE
    let mut buf = vec![0u8; 4 * usize::try_from(libc::PATH_MAX).unwrap_or(1024)];
    // SAFETY: `buf` holds `buf.len()` writable bytes, the size passed.
    let written = unsafe {
        libc::proc_pidpath(
            pid.cast_signed(),
            buf.as_mut_ptr().cast(),
            u32::try_from(buf.len()).unwrap_or(u32::MAX),
        )
    };
    if written <= 0 {
        return None;
    }
    buf.truncate(usize::try_from(written).ok()?);
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&buf)))
}

/// The executable a live pid is running, when the platform will say.
#[cfg(all(unix, not(target_os = "linux"), not(target_os = "macos")))]
pub fn exe_of_pid(_pid: u32) -> Option<std::path::PathBuf> {
    None
}

/// The executable a live pid is running, when the platform will say.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "FFI: OpenProcess and QueryFullProcessImageNameW"
)]
pub fn exe_of_pid(pid: u32) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: the handle is checked for null before use and closed once; `buf`
    // holds `len` writable UTF-16 units, the size passed.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32_768];
        let mut len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &raw mut len) != 0;
        CloseHandle(handle);
        if !ok {
            return None;
        }
        buf.truncate(usize::try_from(len).unwrap_or(usize::MAX));
        Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf)))
    }
}

/// When `pid` was created, as a `FILETIME`, or `None` when it cannot be opened.
#[cfg(windows)]
#[expect(unsafe_code, reason = "FFI: OpenProcess and GetProcessTimes")]
pub fn process_created(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: the handle is checked for null before use and closed once; the
    // four FILETIMEs are valid out pointers.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let ok = GetProcessTimes(
            handle,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        );
        CloseHandle(handle);
        (ok != 0)
            .then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// When `pid` started, in clock ticks since boot, or `None` when it is gone.
#[cfg(target_os = "linux")]
pub fn process_created(pid: u32) -> Option<u64> {
    let line = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    Some(crate::container::stat::parse_stat(&line)?.start_ticks)
}

/// When `pid` started, in microseconds since the Unix epoch, or `None` when
/// it cannot be read.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::proc_pidinfo")]
pub fn process_created(pid: u32) -> Option<u64> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = i32::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: `info` holds `size` writable bytes, the size passed.
    let written = unsafe {
        libc::proc_pidinfo(
            pid.cast_signed(),
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: proc_pidinfo filled all `size` bytes.
    let info = unsafe { info.assume_init() };
    info.pbi_start_tvsec
        .checked_mul(1_000_000)?
        .checked_add(info.pbi_start_tvusec)
}

/// When `pid` started: this target has no cheap way to ask.
#[cfg(all(unix, not(target_os = "linux"), not(target_os = "macos")))]
pub fn process_created(_pid: u32) -> Option<u64> {
    None
}

/// The id of this boot of the system. On Linux [`process_created`] counts from
/// the boot, so a value read in another boot names another process.
#[cfg(target_os = "linux")]
pub fn boot_id() -> Option<String> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().to_owned())
}

/// The id of this boot: `None` where [`process_created`] is an absolute time.
#[cfg(not(target_os = "linux"))]
pub fn boot_id() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_is_alive_detects_own_process_and_not_an_exited_one() {
        assert!(pid_is_alive(std::process::id()));
        // A child that has exited and been waited for is not alive. The test
        // binary itself is the child: `--list` prints the test names and exits.
        let mut child = std::process::Command::new(std::env::current_exe().expect("current_exe"))
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("spawn the test binary");
        let dead = child.id();
        child.wait().expect("wait for the child");
        assert!(!pid_is_alive(dead), "pid {dead} exited but reads as alive");
    }

    #[cfg(unix)]
    #[test]
    fn kill_pid_ends_a_process_that_does_not_lead_its_group() {
        // The child stays in this test's process group, as a daemon spawned by
        // an older `daemon restart` stays in its caller's group.
        let mut child = std::process::Command::new(std::env::current_exe().expect("current_exe"))
            .args(["--exact", "pid::tests::a_child_that_waits", "--ignored"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn the test binary");
        kill_pid(child.id());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let ended = loop {
            if child.try_wait().expect("poll the child").is_some() {
                break true;
            }
            if std::time::Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        if !ended {
            child.kill().expect("end the child");
            child.wait().expect("reap the child");
        }
        assert!(ended, "kill_pid left the child running");
    }

    /// The child of the test above: it waits until it is killed.
    #[test]
    #[ignore = "run only as the child of kill_pid_ends_a_process_that_does_not_lead_its_group"]
    fn a_child_that_waits() {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }

    #[test]
    fn exe_of_pid_names_this_test_binary() {
        let seen = exe_of_pid(std::process::id()).expect("this process is running something");
        let own = std::env::current_exe().expect("current_exe");
        // Compare by file name: the two APIs can disagree on canonicalization
        // (extended-length prefixes on Windows, symlinked paths on Unix), and the
        // caller's question is "the same program", not "the same spelling".
        assert_eq!(seen.file_name(), own.file_name(), "{seen:?} vs {own:?}");
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn process_created_is_stable_for_a_live_pid_and_absent_for_a_dead_one() {
        let own = process_created(std::process::id()).expect("this process has a start time");
        assert_eq!(process_created(std::process::id()), Some(own));
        assert_eq!(process_created(dead_pid()), None);
    }

    /// A pid no process has: above the largest pid of each system (Linux
    /// `pid_max` is at most 2^22, macOS 99 999, Windows far below 2^31). A
    /// pid of an ended child is no proof on Windows, which keeps the process
    /// while a handle is open and gives a pid again soon.
    fn dead_pid() -> u32 {
        2_147_483_644
    }

    #[test]
    fn exe_of_pid_says_nothing_about_a_pid_that_is_not_running() {
        // Nothing is proven about a dead pid, and a caller must read that as
        // "not mine" rather than as a match.
        assert_eq!(exe_of_pid(dead_pid()), None);
    }
}
