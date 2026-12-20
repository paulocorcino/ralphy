//! The session of a console, where no job or cgroup leaf exists: macOS, and
//! Linux when systemd does not delegate a cgroup to the daemon. The leader
//! leads a session, and a job-control shell puts each job in a process group
//! of its own inside it, so the session, not the group, holds the console.

use std::collections::BTreeSet;
use std::io;

use super::{process_facts, Totals};

/// A console's session, named by the leader the daemon started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessGroup {
    leader: u32,
    /// The leader's start time when the console started; `None` when it
    /// could not be read.
    leader_created: Option<u64>,
}

impl ProcessGroup {
    /// The session that `leader` leads; the PTY starts it in a session of its own.
    pub fn new(leader: u32) -> Self {
        Self {
            leader,
            leader_created: crate::pid::process_created(leader),
        }
    }

    pub fn leader(&self) -> u32 {
        self.leader
    }

    /// The pids in the session now. A child that called `setsid` is not one,
    /// and a process that ended and waits to be reaped is not one either.
    pub fn members(&self) -> io::Result<Vec<u32>> {
        if !self.holds_its_session() {
            return Ok(Vec::new());
        }
        Ok(session_of(self.leader)?
            .into_iter()
            .map(|m| m.pid)
            .collect())
    }

    /// The resident memory of the members alive now. CPU and I/O are unknown:
    /// a member that ended is not counted anywhere.
    pub fn totals(&self) -> Totals {
        let memory = self.members().ok().and_then(|pids| {
            pids.iter()
                .map(|&pid| process_facts(pid))
                .filter(|facts| facts.created.is_some())
                .map(|facts| facts.memory)
                .sum()
        });
        Totals {
            memory,
            ..Totals::default()
        }
    }

    /// Ends every member now with a signal to each process group of the
    /// session, never to a pid read from a list (ADR-0088 D5, amendment
    /// 2026-12-20): a group id stays reserved while the group has a member.
    /// The leader's group first, then each group of the session; a zombie
    /// is no member, so its group is not signalled again.
    pub fn end(&self) -> io::Result<()> {
        if !self.holds_its_session() {
            return Ok(());
        }
        end_group(self.leader)?;
        for _ in 0..END_ROUNDS {
            let groups: BTreeSet<u32> = session_of(self.leader)?
                .into_iter()
                .map(|m| m.group)
                .collect();
            if groups.is_empty() {
                break;
            }
            let mut first = Ok(());
            for group in groups {
                let ended = end_group(group);
                if first.is_ok() {
                    first = ended;
                }
            }
            first?;
        }
        Ok(())
    }

    /// Whether the session id is still this console's. A session id stays
    /// reserved while the session has a member, so a leader's pid that now
    /// names a process with another start time means the session is empty
    /// and the pid leads something else.
    fn holds_its_session(&self) -> bool {
        match (
            self.leader_created,
            crate::pid::process_created(self.leader),
        ) {
            (Some(then), Some(now)) => then == now,
            _ => true,
        }
    }
}

/// One process of a session, with its process group.
#[derive(Debug, Clone, Copy)]
struct Member {
    pid: u32,
    group: u32,
}

#[expect(unsafe_code, reason = "FFI: libc::killpg")]
fn end_group(group: u32) -> io::Result<()> {
    // A group of 0 or 1 would be this process's group or init's.
    if group <= 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "no process group to end",
        ));
    }
    let group = libc::pid_t::try_from(group).map_err(io::Error::other)?;
    // SAFETY: killpg takes plain integers and touches no memory.
    if unsafe { libc::killpg(group, libc::SIGKILL) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ESRCH) => Ok(()),
        // macOS refuses a group whose members are exiting already (measured on
        // macOS 12.7.6); `end` lists the session again for a group that lives.
        Some(libc::EPERM) if cfg!(target_os = "macos") => Ok(()),
        _ => Err(error),
    }
}

/// How many times `end` lists the session again for a group that a fork
/// made while it was ending the others.
const END_ROUNDS: usize = 3;

/// Makes the daemon the parent of an orphan of its consoles, so it can still
/// see and reap it. A child that calls `setsid` still leaves the group.
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "FFI: libc::prctl")]
pub fn become_subreaper() -> io::Result<()> {
    let on: libc::c_ulong = 1;
    // SAFETY: PR_SET_CHILD_SUBREAPER reads one integer and touches no memory.
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, on) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The processes whose `/proc/<pid>/stat` names `leader` as their session. A
/// process that ends between the list and its read is left out.
#[cfg(target_os = "linux")]
fn session_of(leader: u32) -> io::Result<Vec<Member>> {
    let mut members = Vec::new();
    for entry in std::fs::read_dir("/proc")? {
        let entry = entry?;
        // `self` and `thread-self` name a process that has a number too.
        if !entry
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        match super::stat::parse_stat(&stat) {
            Some(stat) if stat.session == leader && !stat.zombie => members.push(Member {
                pid: stat.pid,
                group: stat.group,
            }),
            Some(_) | None => {}
        }
    }
    Ok(members)
}

/// The live processes of this user whose session is `leader`'s. `getsid`
/// reads a process of another session (macOS 12, measured).
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::getsid")]
fn session_of(leader: u32) -> io::Result<Vec<Member>> {
    let session = libc::pid_t::try_from(leader).map_err(io::Error::other)?;
    Ok(own_pids()?
        .into_iter()
        // SAFETY: getsid takes a plain integer and touches no memory.
        .filter(|&pid| unsafe { libc::getsid(pid) } == session)
        .filter_map(live_member)
        .collect())
}

/// `pid` with its process group, or `None` when it has ended, a zombie too.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::proc_pidinfo")]
fn live_member(pid: libc::pid_t) -> Option<Member> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = i32::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: `info` holds `size` writable bytes, the size passed.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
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
    (info.pbi_status != libc::SZOMB).then_some(Member {
        pid: u32::try_from(pid).ok()?,
        group: info.pbi_pgid,
    })
}

/// The pids of this user, from `proc_listpids(PROC_UID_ONLY)`: the daemon
/// cannot signal a process of another user, so it does not list them.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::proc_listpids and libc::geteuid")]
fn own_pids() -> io::Result<Vec<libc::pid_t>> {
    // libproc.h; the libc crate does not export it.
    const PROC_UID_ONLY: u32 = 4;
    // SAFETY: geteuid takes no argument and cannot fail.
    let uid = unsafe { libc::geteuid() };
    let mut capacity = 1024;
    loop {
        let mut buf: Vec<libc::pid_t> = vec![0; capacity];
        let bytes =
            libc::c_int::try_from(capacity * size_of::<libc::pid_t>()).map_err(io::Error::other)?;
        // SAFETY: `buf` holds `bytes` writable bytes; the call writes pids only there.
        let filled =
            unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, buf.as_mut_ptr().cast(), bytes) };
        let Ok(filled) = usize::try_from(filled) else {
            return Err(io::Error::last_os_error());
        };
        let count = filled / size_of::<libc::pid_t>();
        if count < capacity {
            buf.truncate(count);
            buf.retain(|&pid| pid > 0);
            return Ok(buf);
        }
        capacity *= 4;
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn session_of(_leader: u32) -> io::Result<Vec<Member>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(test)]
mod tests;
