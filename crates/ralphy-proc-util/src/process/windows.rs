//! The native reads of the Windows process table and of one start time.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::{Mutex, PoisonError};

use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::{FILETIME, STATUS_INFO_LENGTH_MISMATCH, STATUS_SUCCESS};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::{windows_buffer, ProcessEntry, StartTime};

/// The first size of the buffer, in 8-byte words: 512 KiB. A table of 520
/// processes and ~9,800 threads took 1.1 MiB (research `windows.md` §8).
const FIRST_WORDS: usize = 64 * 1024;
/// Words added above the size the kernel asks for, for the processes and
/// threads that start between two calls.
const SPARE_WORDS: usize = 4 * 1024;
/// Calls before a table that keeps growing is an error.
const ATTEMPTS: usize = 8;

/// The buffer of the last read, kept so a read allocates only when the table grows.
static BUFFER: Mutex<Vec<u64>> = Mutex::new(Vec::new());

pub(super) fn table() -> io::Result<Vec<ProcessEntry>> {
    read_raw(windows_buffer::parse)
}

/// Reads the table into the kept buffer and hands `use_buffer` its filled
/// bytes and the address they start at.
pub(super) fn read_raw<R>(use_buffer: impl FnOnce(&[u8], u64) -> R) -> io::Result<R> {
    let mut buf = BUFFER.lock().unwrap_or_else(PoisonError::into_inner);
    if buf.is_empty() {
        buf.resize(FIRST_WORDS, 0);
    }
    for _ in 0..ATTEMPTS {
        match query(&mut buf)? {
            Query::Filled(len) => return Ok(use_buffer(filled_bytes(&buf, len), base_of(&buf))),
            Query::Needs(len) => buf.resize(len.div_ceil(8) + SPARE_WORDS, 0),
        }
    }
    Err(io::Error::other(
        "the process table kept growing while it was read",
    ))
}

enum Query {
    /// The kernel wrote this many bytes.
    Filled(usize),
    /// The buffer is too small: the kernel needs this many bytes.
    Needs(usize),
}

#[expect(unsafe_code, reason = "FFI: NtQuerySystemInformation")]
fn query(buf: &mut [u64]) -> io::Result<Query> {
    let capacity = u32::try_from(size_of_val(buf)).map_err(io::Error::other)?;
    let mut written = 0u32;
    // SAFETY: `buf` holds `capacity` writable bytes, 8-byte aligned, and
    // `written` is a valid out pointer.
    let status = unsafe {
        NtQuerySystemInformation(
            SystemProcessInformation,
            buf.as_mut_ptr().cast(),
            capacity,
            &raw mut written,
        )
    };
    let written = usize::try_from(written).map_err(io::Error::other)?;
    match status {
        STATUS_SUCCESS => Ok(Query::Filled(written)),
        STATUS_INFO_LENGTH_MISMATCH => Ok(Query::Needs(written.max(size_of_val(buf) * 2))),
        _ => Err(io::Error::other(format!(
            "reading the process table failed: status {status:#x}"
        ))),
    }
}

/// The first `len` bytes the kernel wrote into `buf`.
#[expect(unsafe_code, reason = "a byte view of the buffer the kernel filled")]
fn filled_bytes(buf: &[u64], len: usize) -> &[u8] {
    let len = len.min(size_of_val(buf));
    // SAFETY: `len` is at most the byte size of `buf`, which lives as long as
    // the returned slice, and every byte of a `u64` is a valid `u8`.
    unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len) }
}

/// The address of the buffer, which the pointers in the table count from.
fn base_of(buf: &[u64]) -> u64 {
    u64::try_from(buf.as_ptr().addr()).unwrap_or(u64::MAX)
}

/// When `pid` started, or `None` when it cannot be opened.
#[expect(unsafe_code, reason = "FFI: OpenProcess and GetProcessTimes")]
pub(super) fn start_time(pid: u32) -> Option<StartTime> {
    // SAFETY: a non-null handle from OpenProcess is owned by nobody else, so
    // OwnedHandle closes it once.
    let process = unsafe {
        let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if raw.is_null() {
            return None;
        }
        OwnedHandle::from_raw_handle(raw)
    };
    let mut t = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut t;
    // SAFETY: the handle is open and the four FILETIMEs are valid out pointers.
    let ok = unsafe { GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) };
    (ok != 0).then(|| StartTime(filetime_ticks(t[0])))
}

/// A `FILETIME` as one count of 100-nanosecond ticks.
fn filetime_ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}
