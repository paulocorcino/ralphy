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

/// Makes this process the parent of each orphan of its consoles. An ended
/// orphan then stays a zombie until [`super::OrphanReaper`] removes it. A child
/// that calls `setsid` leaves the session of its console, and still comes here.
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

/// The processes of the table whose session is `leader`'s, zombies left out.
/// A process that ends between the list and its read is left out.
#[cfg(target_os = "linux")]
fn session_of(leader: u32) -> io::Result<Vec<Member>> {
    use crate::process::{proc_dir, PROC};
    Ok(proc_dir::stats(std::path::Path::new(PROC))?
        .into_iter()
        .filter(|stat| stat.session == leader && !stat.zombie)
        .map(|stat| Member {
            pid: stat.pid,
            group: stat.group,
        })
        .collect())
}

/// The live processes of this user whose session is `leader`'s. `getsid`
/// reads a process of another session (macOS 12, measured).
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::getsid and libc::geteuid")]
fn session_of(leader: u32) -> io::Result<Vec<Member>> {
    let session = libc::pid_t::try_from(leader).map_err(io::Error::other)?;
    // SAFETY: geteuid takes no argument and cannot fail.
    let uid = unsafe { libc::geteuid() };
    Ok(crate::process::macos::user_pids(uid)?
        .into_iter()
        .filter_map(|pid| libc::pid_t::try_from(pid).ok())
        // SAFETY: getsid takes a plain integer and touches no memory.
        .filter(|&pid| unsafe { libc::getsid(pid) } == session)
        .filter_map(|pid| live_member(pid, uid))
        .collect())
}

/// `pid` with its process group when it runs as `uid`, or `None` when it
/// has ended, a zombie too. The daemon cannot signal another user's process,
/// so it is no member.
#[cfg(target_os = "macos")]
fn live_member(pid: libc::pid_t, uid: libc::uid_t) -> Option<Member> {
    let pid = u32::try_from(pid).ok()?;
    let info = crate::process::macos::pid_info::<libc::proc_bsdinfo>(pid)?;
    (info.pbi_status != libc::SZOMB && info.pbi_uid == uid).then_some(Member {
        pid,
        group: info.pbi_pgid,
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn session_of(_leader: u32) -> io::Result<Vec<Member>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(test)]
mod tests;
