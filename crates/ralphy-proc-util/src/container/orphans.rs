//! The removal of ended orphans that the kernel gave to this process, which is
//! the subreaper of its consoles (ADR-0088 D2, amendment 2027-01-02).

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use crate::container::stat::ProcStat;
use crate::process::{proc_dir, StartTime, PROC};

/// Removes ended orphans, and never a process that this process started
/// itself: the exit code of such a process belongs to the code that waits for it.
#[derive(Debug, Default)]
pub struct OrphanReaper {
    /// Processes seen with another parent, so started by another process.
    foreign: BTreeSet<(u32, StartTime)>,
}

impl OrphanReaper {
    /// Removes each ended orphan from the process table, and returns how many.
    ///
    /// # Errors
    /// `/proc` cannot be read, or the system refuses a wait.
    pub fn reap(&mut self) -> io::Result<usize> {
        let me = std::process::id();
        let table = proc_dir::stats(Path::new(PROC))?;
        let Some(own_session) = table.iter().find(|p| p.pid == me).map(|p| p.session) else {
            return Ok(0);
        };
        self.remember_foreign(&table, me);
        let mut reaped = 0;
        for orphan in table.iter().filter(|p| p.parent == me && p.zombie) {
            if self.is_adopted(orphan, own_session) && wait_for(orphan.pid)? {
                reaped += 1;
            }
        }
        Ok(reaped)
    }

    /// Adds the processes that have another parent now, and forgets those that are gone.
    fn remember_foreign(&mut self, table: &[ProcStat], me: u32) {
        let known = std::mem::take(&mut self.foreign);
        self.foreign = table
            .iter()
            .filter(|p| p.parent != me || known.contains(&identity(p)))
            .map(identity)
            .collect();
    }

    /// Whether another process started `child`. A child is born in the session
    /// of its parent and can leave it only for a session that it leads, so a
    /// child of ours is in our session or leads its own. One that leads its own
    /// is an orphan only when it was seen with another parent.
    fn is_adopted(&self, child: &ProcStat, own_session: u32) -> bool {
        let in_a_session_of_another = child.session != own_session && child.session != child.pid;
        in_a_session_of_another || self.foreign.contains(&identity(child))
    }
}

/// The pid with the start time: a pid alone can name a later process.
fn identity(process: &ProcStat) -> (u32, StartTime) {
    (process.pid, StartTime::from_stored(process.start_ticks))
}

/// Takes the exit status of the ended child `pid`. `false` when it is no child any more.
#[expect(unsafe_code, reason = "FFI: libc::waitpid")]
fn wait_for(pid: u32) -> io::Result<bool> {
    let pid = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
    // SAFETY: a null status pointer is allowed, and the pid is a plain integer.
    let waited = unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) };
    if waited != -1 {
        return Ok(waited == pid);
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ECHILD) => Ok(false),
        _ => Err(error),
    }
}
