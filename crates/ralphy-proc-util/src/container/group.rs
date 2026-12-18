//! The process group of a console, where no job or cgroup leaf exists: macOS,
//! and Linux when systemd does not delegate a cgroup to the daemon.

use std::io;

use super::{process_facts, Totals};

/// A console's process group, named by the leader the daemon started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessGroup {
    leader: u32,
}

impl ProcessGroup {
    /// The group that `leader` leads; the daemon starts it in a group of its own.
    pub fn new(leader: u32) -> Self {
        Self { leader }
    }

    pub fn leader(&self) -> u32 {
        self.leader
    }

    /// The pids in the group now. A child that called `setsid` is not one.
    pub fn members(&self) -> io::Result<Vec<u32>> {
        members_of(self.leader)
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

    /// Ends every member now; a group that has no member left is ended already.
    #[expect(unsafe_code, reason = "FFI: libc::killpg")]
    pub fn end(&self) -> io::Result<()> {
        // A group of 0 or 1 would be this process's group or init's.
        if self.leader <= 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no process group to end",
            ));
        }
        let group = libc::pid_t::try_from(self.leader).map_err(io::Error::other)?;
        // SAFETY: killpg takes plain integers and touches no memory.
        if unsafe { libc::killpg(group, libc::SIGKILL) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ESRCH) => Ok(()),
            _ => Err(error),
        }
    }
}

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

/// The pids whose `/proc/<pid>/stat` names `leader` as their group. A process
/// that ends between the list and its read is left out.
#[cfg(target_os = "linux")]
fn members_of(leader: u32) -> io::Result<Vec<u32>> {
    let mut pids = Vec::new();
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
            Some(stat) if stat.group == leader => pids.push(stat.pid),
            Some(_) | None => {}
        }
    }
    Ok(pids)
}

/// The pids of the group `leader`, from `proc_listpids(PROC_PGRP_ONLY)`.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "FFI: libc::proc_listpids")]
fn members_of(leader: u32) -> io::Result<Vec<u32>> {
    // libproc.h; the libc crate does not export it.
    const PROC_PGRP_ONLY: u32 = 2;
    let mut capacity = 256;
    loop {
        let mut buf: Vec<libc::pid_t> = vec![0; capacity];
        let bytes =
            libc::c_int::try_from(capacity * size_of::<libc::pid_t>()).map_err(io::Error::other)?;
        // SAFETY: `buf` holds `bytes` writable bytes; the call writes pids only there.
        let filled =
            unsafe { libc::proc_listpids(PROC_PGRP_ONLY, leader, buf.as_mut_ptr().cast(), bytes) };
        let Ok(filled) = usize::try_from(filled) else {
            return Err(io::Error::last_os_error());
        };
        let count = filled / size_of::<libc::pid_t>();
        if count < capacity {
            buf.truncate(count);
            return Ok(buf
                .into_iter()
                .filter_map(|p| u32::try_from(p).ok())
                .collect());
        }
        capacity *= 4;
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn members_of(_leader: u32) -> io::Result<Vec<u32>> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}
