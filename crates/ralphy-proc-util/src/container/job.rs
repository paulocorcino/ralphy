//! The Windows job of one console, the completion port that reports its
//! members, and the named event that lets the launcher start the agent.
//!
//! The job handle lives only in the daemon: `KILL_ON_JOB_CLOSE` acts when the
//! last handle closes (ADR-0088, amendment of 2026-11-16).

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, ERROR_MORE_DATA, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectAssociateCompletionPortInformation,
    JobObjectBasicAndIoAccountingInformation, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECTINFOCLASS, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
    JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_PROCESS_ID_LIST,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, OpenProcess, SetEvent, TerminateProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};
use windows_sys::Win32::System::IO::{CreateIoCompletionPort, GetQueuedCompletionStatus};

use super::{process_facts, MemberEvent, Totals};

/// The exit code of a process ended by the job, or by a failed assignment.
const ENDED: u32 = 1;
/// The pids a member list holds before it is asked again with more room.
const FIRST_CAPACITY: usize = 64;

// The job messages of `winnt.h`; windows-sys has them only behind its
// `Win32_System_SystemServices` feature.
const JOB_OBJECT_MSG_ACTIVE_PROCESS_ZERO: u32 = 4;
const JOB_OBJECT_MSG_NEW_PROCESS: u32 = 6;
const JOB_OBJECT_MSG_EXIT_PROCESS: u32 = 7;
const JOB_OBJECT_MSG_ABNORMAL_EXIT_PROCESS: u32 = 8;

/// Owns a handle that a successful call returned, or the OS error of a failed one.
#[expect(
    unsafe_code,
    reason = "FFI: GetLastError, and taking ownership of a handle"
)]
fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() || raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a valid handle that the call just returned to this
    // process and that nobody else owns, so OwnedHandle closes it once.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// `name` as a null-terminated UTF-16 string.
pub(super) fn wide(name: &str) -> Vec<u16> {
    OsStr::new(name).encode_wide().chain(Some(0)).collect()
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The completion port that reports the members of every job made with it.
#[derive(Debug)]
pub struct JobPort {
    port: OwnedHandle,
}

impl JobPort {
    #[expect(unsafe_code, reason = "FFI: CreateIoCompletionPort")]
    pub fn new() -> io::Result<Self> {
        // SAFETY: a new port that is tied to no file takes no pointer.
        let raw =
            unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, std::ptr::null_mut(), 0, 1) };
        Ok(Self { port: owned(raw)? })
    }

    /// The next change in a member list, with the key of its job, or `None`
    /// when `timeout` passes first. Windows does not promise every message.
    pub fn next(&self, timeout: Duration) -> Option<(u64, MemberEvent)> {
        let deadline = Instant::now() + timeout;
        loop {
            let (message, key, value) =
                self.dequeue(deadline.saturating_duration_since(Instant::now()))?;
            if let Some(event) = member_event(message, value) {
                return Some((key, event));
            }
        }
    }

    #[expect(unsafe_code, reason = "FFI: GetQueuedCompletionStatus")]
    fn dequeue(&self, wait: Duration) -> Option<(u32, u64, usize)> {
        // u32::MAX is INFINITE; a longer wait is cut just below it.
        let ms = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX - 1);
        let (mut message, mut key) = (0u32, 0usize);
        let mut value = std::ptr::null_mut();
        // SAFETY: the port is open and the three out pointers are valid.
        let ok = unsafe {
            GetQueuedCompletionStatus(
                self.port.as_raw_handle(),
                &raw mut message,
                &raw mut key,
                &raw mut value,
                ms,
            )
        };
        // A job message carries the pid in the place of the OVERLAPPED pointer.
        (ok != 0).then(|| {
            (
                message,
                u64::try_from(key).unwrap_or(u64::MAX),
                value.addr(),
            )
        })
    }
}

fn member_event(message: u32, value: usize) -> Option<MemberEvent> {
    let pid = u32::try_from(value).ok();
    match message {
        JOB_OBJECT_MSG_NEW_PROCESS => pid.map(MemberEvent::Entered),
        JOB_OBJECT_MSG_EXIT_PROCESS | JOB_OBJECT_MSG_ABNORMAL_EXIT_PROCESS => {
            pid.map(MemberEvent::Left)
        }
        JOB_OBJECT_MSG_ACTIVE_PROCESS_ZERO => Some(MemberEvent::Empty),
        _ => None,
    }
}

/// The job of one console. Dropping it closes the last handle, which ends
/// every member.
#[derive(Debug)]
pub struct Job {
    handle: OwnedHandle,
}

impl Job {
    /// A job that ends its members when it closes, lets a child leave only when
    /// it asks to, and reports to `port` under `key`.
    #[expect(unsafe_code, reason = "FFI: CreateJobObjectW")]
    pub fn create(port: &JobPort, key: u64) -> io::Result<Self> {
        // SAFETY: an unnamed job with default security takes no pointer.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        let job = Self {
            handle: owned(raw)?,
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        job.set(JobObjectExtendedLimitInformation, &limits)?;
        let key = usize::try_from(key).map_err(io::Error::other)?;
        let report = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: std::ptr::without_provenance_mut(key),
            CompletionPort: port.port.as_raw_handle(),
        };
        job.set(JobObjectAssociateCompletionPortInformation, &report)?;
        Ok(job)
    }

    #[expect(unsafe_code, reason = "FFI: SetInformationJobObject")]
    fn set<T>(&self, class: JOBOBJECTINFOCLASS, info: &T) -> io::Result<()> {
        let size = u32::try_from(size_of::<T>()).map_err(io::Error::other)?;
        // SAFETY: the job is open and `info` is a live `T` of `size` bytes,
        // the struct that `class` names.
        check(unsafe {
            SetInformationJobObject(
                self.handle.as_raw_handle(),
                class,
                std::ptr::from_ref(info).cast(),
                size,
            )
        })
    }

    /// Puts the process `pid`, which the caller started, in this job. On a
    /// failure the process is ended, so it never runs outside the job.
    #[expect(
        unsafe_code,
        reason = "FFI: OpenProcess, AssignProcessToJobObject and TerminateProcess"
    )]
    pub fn assign(&self, pid: u32) -> io::Result<()> {
        // SAFETY: OpenProcess takes plain integers.
        let raw = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
        let process = owned(raw)?;
        // SAFETY: both handles are open.
        let assigned = check(unsafe {
            AssignProcessToJobObject(self.handle.as_raw_handle(), process.as_raw_handle())
        });
        if assigned.is_err() {
            // SAFETY: the process handle is open, with PROCESS_TERMINATE.
            check(unsafe { TerminateProcess(process.as_raw_handle(), ENDED) })?;
        }
        assigned
    }

    /// The pids of the members alive now.
    pub fn members(&self) -> io::Result<Vec<u32>> {
        let mut capacity = FIRST_CAPACITY;
        loop {
            if let Some(pids) = self.member_list(capacity)? {
                return Ok(pids);
            }
            capacity *= 4;
        }
    }

    /// The member list when it fits in `capacity` pids, else `None`.
    #[expect(unsafe_code, reason = "FFI: QueryInformationJobObject")]
    fn member_list(&self, capacity: usize) -> io::Result<Option<Vec<u32>>> {
        let first = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList)
            / size_of::<usize>();
        let mut buf = vec![0usize; first + capacity];
        let bytes = u32::try_from(buf.len() * size_of::<usize>()).map_err(io::Error::other)?;
        // SAFETY: the job is open and `buf` holds `bytes` writable bytes, aligned
        // for the list, whose ids are `usize` like the buffer.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle.as_raw_handle(),
                JobObjectBasicProcessIdList,
                buf.as_mut_ptr().cast(),
                bytes,
                std::ptr::null_mut(),
            )
        };
        // SAFETY: as above; GetLastError only reads this thread's last error.
        if ok == 0 && unsafe { GetLastError() } == ERROR_MORE_DATA {
            return Ok(None);
        }
        check(ok)?;
        // SAFETY: the call succeeded, so the start of `buf` holds the list header.
        let header = unsafe {
            buf.as_ptr()
                .cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>()
                .read()
        };
        if header.NumberOfAssignedProcesses > header.NumberOfProcessIdsInList {
            return Ok(None);
        }
        let count = usize::try_from(header.NumberOfProcessIdsInList).map_err(io::Error::other)?;
        let ids = buf.get(first..first + count).unwrap_or_default();
        Ok(Some(
            ids.iter()
                .filter_map(|&id| u32::try_from(id).ok())
                .collect(),
        ))
    }

    /// CPU and I/O from the job's accounting, which counts members that already
    /// ended; memory and commit summed over the members alive now.
    pub fn totals(&self) -> Totals {
        let accounting = self.accounting();
        let (memory, commit) = self.members().map_or((None, None), |pids| memory_of(&pids));
        Totals {
            cpu_ms: accounting.and_then(|a| {
                let ticks = a
                    .BasicInfo
                    .TotalUserTime
                    .checked_add(a.BasicInfo.TotalKernelTime)?;
                u64::try_from(ticks / 10_000).ok()
            }),
            io_bytes: accounting.map(|a| {
                let io = a.IoInfo;
                io.ReadTransferCount
                    .saturating_add(io.WriteTransferCount)
                    .saturating_add(io.OtherTransferCount)
            }),
            memory,
            commit,
        }
    }

    #[expect(unsafe_code, reason = "FFI: QueryInformationJobObject")]
    fn accounting(&self) -> Option<JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION> {
        let mut info = JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION::default();
        let size = u32::try_from(size_of_val(&info)).ok()?;
        // SAFETY: the job is open and `info` is a writable struct of `size`
        // bytes, the one the class names.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle.as_raw_handle(),
                JobObjectBasicAndIoAccountingInformation,
                std::ptr::from_mut(&mut info).cast(),
                size,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(info)
    }

    /// Ends every member now.
    #[expect(unsafe_code, reason = "FFI: TerminateJobObject")]
    pub fn end(&self) -> io::Result<()> {
        // SAFETY: the job is open.
        check(unsafe { TerminateJobObject(self.handle.as_raw_handle(), ENDED) })
    }
}

/// The summed memory and commit of `pids`; a member that ended since the list
/// was read is left out, and a member alive with an unknown fact makes the sum unknown.
fn memory_of(pids: &[u32]) -> (Option<u64>, Option<u64>) {
    let alive: Vec<_> = pids
        .iter()
        .map(|&pid| process_facts(pid))
        .filter(|facts| facts.created.is_some())
        .collect();
    (
        alive.iter().map(|f| f.memory).sum(),
        alive.iter().map(|f| f.commit).sum(),
    )
}

/// The named event the daemon sets once the launcher is in its console's job.
#[derive(Debug)]
pub struct ReadyEvent {
    event: OwnedHandle,
}

impl ReadyEvent {
    /// A new event, not set; a name that already exists is refused, so no other
    /// process can hold the event and set it first.
    #[expect(unsafe_code, reason = "FFI: CreateEventW and GetLastError")]
    pub fn create(name: &str) -> io::Result<Self> {
        let name = wide(name);
        // SAFETY: `name` is a live null-terminated UTF-16 string.
        let raw = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
        // SAFETY: GetLastError only reads this thread's last error.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let event = owned(raw)?;
        if existed {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the ready event already exists",
            ));
        }
        Ok(Self { event })
    }

    #[expect(unsafe_code, reason = "FFI: SetEvent")]
    pub fn set(&self) -> io::Result<()> {
        // SAFETY: the event is open.
        check(unsafe { SetEvent(self.event.as_raw_handle()) })
    }
}
