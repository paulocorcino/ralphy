//! The process table and the start time of a process: one reader of the whole
//! table and one start-time type per platform (ADR-0107 D3). A pid read here
//! is data: nothing in this module acts on a process. A fact the system does
//! not let Ralphy read is `None`, never zero (ADR-0088 D12).

use std::io;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;

#[cfg_attr(
    not(target_os = "macos"),
    expect(
        dead_code,
        reason = "only macOS reads native tasks; the tests read the rest"
    )
)]
pub(crate) mod macos;
#[cfg_attr(
    not(target_os = "linux"),
    expect(dead_code, reason = "only Linux reads /proc; the tests read the table")
)]
pub(crate) mod proc_dir;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unix_tests;
#[cfg(windows)]
mod windows;
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only Windows reads this buffer")
)]
mod windows_buffer;
#[cfg(windows)]
mod windows_image;

/// When a process started, in this platform's own unit: `FILETIME` ticks on
/// Windows, clock ticks since boot on Linux, microseconds since the Unix epoch
/// on macOS. Together with the pid it names one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StartTime(u64);

impl StartTime {
    /// The start time a stored value names; the inverse of [`StartTime::stored`].
    pub fn from_stored(value: u64) -> Self {
        Self(value)
    }

    /// The value a file stores; it does not change between releases (program P3).
    pub fn stored(self) -> u64 {
        self.0
    }

    /// The start in milliseconds since the Unix epoch, to show.
    #[cfg(windows)]
    pub fn unix_ms(self) -> Option<u64> {
        /// 100-nanosecond intervals in one millisecond, the unit of a `FILETIME`.
        const TICKS_PER_MS: u64 = 10_000;
        /// Milliseconds from 1601-01-01, the `FILETIME` epoch, to the Unix epoch.
        const UNIX_EPOCH_MS: u64 = 11_644_473_600_000;
        (self.0 / TICKS_PER_MS).checked_sub(UNIX_EPOCH_MS)
    }

    /// The start in milliseconds since the Unix epoch, to show. It counts from
    /// the `btime` of `/proc/stat`, which moves with the wall clock, so two
    /// reads can differ by seconds.
    #[cfg(target_os = "linux")]
    pub fn unix_ms(self) -> Option<u64> {
        use crate::container::stat::{boot_time_s, start_ms};
        let proc_stat = std::fs::read_to_string("/proc/stat").ok()?;
        start_ms(self.0, boot_time_s(&proc_stat)?, clock_ticks()?)
    }

    /// The start in milliseconds since the Unix epoch, to show.
    #[cfg(target_os = "macos")]
    pub fn unix_ms(self) -> Option<u64> {
        Some(self.0 / 1000)
    }

    /// The start in milliseconds since the Unix epoch: unknown on this platform.
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    pub fn unix_ms(self) -> Option<u64> {
        None
    }
}

/// Bytes of I/O since a process started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoCounters {
    pub read_bytes: u64,
    pub write_bytes: u64,
    /// Bytes of the operations that neither read nor write; only Windows counts them.
    pub other_bytes: Option<u64>,
}

/// One process of the table. Every fact is `None` when it is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub parent: Option<u32>,
    pub start: Option<StartTime>,
    /// The name of the image, not its path: the path is read per process.
    pub name: Option<String>,
    /// User and kernel CPU time, in milliseconds.
    pub cpu_ms: Option<u64>,
    /// Resident memory (the working set on Windows), in bytes.
    pub memory: Option<u64>,
    /// Private committed memory, in bytes.
    pub commit: Option<u64>,
    pub io: Option<IoCounters>,
}

/// What is known about one process. Every fact is `None` when it is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessFacts {
    pub pid: u32,
    /// Creation time, in milliseconds since the Unix epoch.
    pub created: Option<u64>,
    /// The start time that, with the pid, names this process.
    pub start: Option<StartTime>,
    pub exe: Option<PathBuf>,
    /// The parent pid; [`crate::container::parents`] reads it for many processes at once.
    pub parent: Option<u32>,
    /// Resident memory (the working set on Windows), in bytes.
    pub memory: Option<u64>,
    /// Private committed memory, in bytes.
    pub commit: Option<u64>,
    /// User and kernel CPU time, in milliseconds.
    pub cpu_ms: Option<u64>,
}

impl ProcessFacts {
    /// The facts of a process that could not be read.
    pub fn unknown(pid: u32) -> Self {
        Self {
            pid,
            created: None,
            start: None,
            exe: None,
            parent: None,
            memory: None,
            commit: None,
            cpu_ms: None,
        }
    }
}

/// Every process of the system, read in one call.
#[cfg(windows)]
pub fn table() -> io::Result<Vec<ProcessEntry>> {
    windows::table()
}

/// Every process of the system, from one walk of `/proc`.
#[cfg(target_os = "linux")]
pub fn table() -> io::Result<Vec<ProcessEntry>> {
    proc_dir::table(Path::new(PROC), clock_ticks())
}

/// Every process of the system, read in one pass.
#[cfg(target_os = "macos")]
pub fn table() -> io::Result<Vec<ProcessEntry>> {
    macos::table()
}

/// Every process of the system: this platform has no reader.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn table() -> io::Result<Vec<ProcessEntry>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// When `pid` started, or `None` when it cannot be read.
#[cfg(windows)]
pub fn start_time(pid: u32) -> Option<StartTime> {
    windows::start_time(pid)
}

/// When `pid` started, or `None` when it is gone.
#[cfg(target_os = "linux")]
pub fn start_time(pid: u32) -> Option<StartTime> {
    let ticks = proc_dir::stat(Path::new(PROC), pid)?.start_ticks;
    Some(StartTime(ticks))
}

/// When `pid` started, or `None` when it cannot be read.
#[cfg(target_os = "macos")]
pub fn start_time(pid: u32) -> Option<StartTime> {
    macos::start_time(pid)
}

/// When `pid` started: this platform has no cheap way to ask.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn start_time(_pid: u32) -> Option<StartTime> {
    None
}

/// The program file of `pid`, to show: on Windows a service has one too, which
/// [`crate::pid::exe_of_pid`] cannot open as a normal user.
#[cfg(windows)]
pub fn image(pid: u32) -> Option<PathBuf> {
    windows_image::path(pid)
}

/// The program file of `pid`, to show.
#[cfg(not(windows))]
pub fn image(pid: u32) -> Option<PathBuf> {
    crate::pid::exe_of_pid(pid)
}

/// The inode of the socket an fd link names, as `socket:[4242]`; `None` for any other file.
pub fn socket_inode(link: &str) -> Option<u64> {
    link.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

/// The inodes of the sockets `pid` holds open. Only a process of this user
/// lets its open files be read: another user's gives an error.
#[cfg(target_os = "linux")]
pub fn socket_inodes(pid: u32) -> io::Result<Vec<u64>> {
    let mut inodes = Vec::new();
    for entry in std::fs::read_dir(Path::new(PROC).join(pid.to_string()).join("fd"))? {
        // A file closed between the list and the read is no socket of the process now.
        let Ok(link) = std::fs::read_link(entry?.path()) else {
            continue;
        };
        inodes.extend(link.to_str().and_then(socket_inode));
    }
    Ok(inodes)
}

/// The root of the process files on Linux.
#[cfg(target_os = "linux")]
pub(crate) const PROC: &str = "/proc";

/// Clock ticks a second, the unit of the times in `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "FFI: libc::sysconf")]
pub(crate) fn clock_ticks() -> Option<u64> {
    // SAFETY: sysconf takes a plain integer and touches no memory.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    u64::try_from(ticks).ok().filter(|&t| t > 0)
}
