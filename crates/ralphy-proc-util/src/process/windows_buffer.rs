//! The parser of a `SystemProcessInformation` buffer: the 64-bit
//! `SYSTEM_PROCESS_INFORMATION` layout of phnt `ntexapi.h`, read from bytes so
//! a recorded buffer drives it on every platform. The thread entries that
//! follow each process are skipped.

use super::{IoCounters, ProcessEntry, StartTime};

/// The size of one process entry without its threads.
const ENTRY_LEN: usize = 0x100;
const NEXT: usize = 0x00;
const CREATE_TIME: usize = 0x20;
const USER_TIME: usize = 0x28;
const KERNEL_TIME: usize = 0x30;
const NAME_LEN: usize = 0x38;
const NAME_PTR: usize = 0x40;
const PID: usize = 0x50;
const PARENT: usize = 0x58;
const WORKING_SET: usize = 0x90;
const PRIVATE_BYTES: usize = 0xC8;
const READ_BYTES: usize = 0xE8;
const WRITE_BYTES: usize = 0xF0;
const OTHER_BYTES: usize = 0xF8;

/// 100-nanosecond intervals in one millisecond, the unit of the CPU times.
const TICKS_PER_MS: u64 = 10_000;

/// The processes of `buf`, read at address `base`. A buffer cut short ends
/// at the last whole entry.
pub(super) fn parse(buf: &[u8], base: u64) -> Vec<ProcessEntry> {
    let mut table = Vec::new();
    let mut at = 0usize;
    while let Some(entry) = buf.get(at..).and_then(|rest| rest.get(..ENTRY_LEN)) {
        table.push(entry_of(entry, buf, base));
        let next = usize::try_from(u32_at(entry, NEXT)).unwrap_or(0);
        match at.checked_add(next) {
            Some(following) if next > 0 => at = following,
            _ => break,
        }
    }
    table
}

fn entry_of(entry: &[u8], buf: &[u8], base: u64) -> ProcessEntry {
    let cpu_ticks = u64_at(entry, USER_TIME).checked_add(u64_at(entry, KERNEL_TIME));
    let create_time = u64_at(entry, CREATE_TIME);
    ProcessEntry {
        pid: pid_at(entry, PID).unwrap_or(0),
        parent: pid_at(entry, PARENT),
        start: (create_time > 0).then(|| StartTime::from_stored(create_time)),
        name: name_of(entry, buf, base),
        cpu_ms: cpu_ticks.map(|ticks| ticks / TICKS_PER_MS),
        memory: Some(u64_at(entry, WORKING_SET)),
        commit: Some(u64_at(entry, PRIVATE_BYTES)),
        io: Some(IoCounters {
            read_bytes: u64_at(entry, READ_BYTES),
            write_bytes: u64_at(entry, WRITE_BYTES),
            other_bytes: Some(u64_at(entry, OTHER_BYTES)),
        }),
    }
}

/// The image name: a UTF-16 string the entry points to inside the buffer.
/// The Idle process has none.
fn name_of(entry: &[u8], buf: &[u8], base: u64) -> Option<String> {
    let len = usize::from(u16::from_le_bytes(bytes_at(entry, NAME_LEN)));
    let start = usize::try_from(u64_at(entry, NAME_PTR).checked_sub(base)?).ok()?;
    let (pairs, _) = buf.get(start..start.checked_add(len)?)?.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
    (!units.is_empty()).then(|| String::from_utf16_lossy(&units))
}

fn pid_at(entry: &[u8], at: usize) -> Option<u32> {
    u32::try_from(u64_at(entry, at)).ok()
}

fn u32_at(entry: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes_at(entry, at))
}

fn u64_at(entry: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes_at(entry, at))
}

/// The `N` bytes at `at`; every offset above lies inside one entry of
/// `ENTRY_LEN` bytes, so the read is whole.
fn bytes_at<const N: usize>(entry: &[u8], at: usize) -> [u8; N] {
    let mut bytes = [0; N];
    if let Some(field) = entry.get(at..at + N) {
        bytes.copy_from_slice(field);
    }
    bytes
}
