//! The start-up pass of the custody record (ADR-0083 D6): end each console that
//! an earlier daemon left, when its root process is proven to be the same.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Custody, Entry};
use crate::session::Session;

/// The identity of a console's root process. A value that cannot be read is
/// `None`, and an entry with a `None` never matches a live process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::session::manager) struct Root {
    pub(super) pid: u32,
    pub(super) created: Option<u64>,
    pub(super) exe: Option<PathBuf>,
}

impl Root {
    /// Whether `live`, the process now at this PID, is this root: the PID and
    /// the creation time are known and equal, and on Windows the executable too.
    /// On Unix the console launcher `exec`s the agent, which changes the
    /// executable and keeps the PID and the start time.
    pub(super) fn matches(&self, live: &Root) -> bool {
        let same_exe = cfg!(unix) || (self.exe.is_some() && self.exe == live.exe);
        self.created.is_some() && self.pid == live.pid && self.created == live.created && same_exe
    }
}

impl Custody {
    /// The start-up pass: end each orphaned root that `live` proves is still
    /// the same process, then mark every entry ended, and each agent that was
    /// active still to start. An entry with no desk record is removed: no
    /// window can bring its console back. A shell in a container stays until it
    /// is cleaned up, unless the system restarted. While the daemon that wrote
    /// the record lives, its consoles are not orphans: the pass ends nothing
    /// and leaves the record as it is.
    pub(in crate::session::manager) fn end_orphans_at_start(
        &self,
        live: impl Fn(u32) -> Option<Root>,
    ) {
        if self.written_in_another_boot() {
            tracing::info!("the system restarted since the custody record was written");
            self.starts.begin_after_reboot();
            let mut entries = self.entries();
            entries.iter_mut().for_each(Entry::end_at_start);
            entries.retain(|e| e.record.is_some());
            drop(entries);
            self.write();
            return;
        }
        if let Some(writer) = self.writer_alive_elsewhere(&live) {
            tracing::warn!(
                pid = writer.pid,
                "another daemon owns these consoles: none was ended at start"
            );
            return;
        }
        self.starts.begin();
        let mut entries = self.entries();
        if entries.is_empty() && !self.found_a_file() {
            return;
        }
        end_orphans(&mut entries, live);
        entries.retain(|e| e.record.is_some() || e.shell.is_some());
        drop(entries);
        self.write();
    }

    /// Whether the record names a boot that is not this one: then none of its
    /// processes lives, and a PID with the same start time is another process.
    fn written_in_another_boot(&self) -> bool {
        self.boot
            .as_ref()
            .is_some_and(|boot| Some(boot) != ralphy_proc_util::pid::boot_id().as_ref())
    }

    /// Whether the start found a record on disk, whole or set aside.
    pub(super) fn found_a_file(&self) -> bool {
        self.path
            .as_ref()
            .is_some_and(|p| p.exists() || p.with_extension("json.bad").exists())
    }
}

/// End the tree of each entry whose root `live` reports with the same PID,
/// creation time and executable, with one log line each; mark every entry
/// ended. Returns the roots it ended.
pub(super) fn end_orphans(entries: &mut [Entry], live: impl Fn(u32) -> Option<Root>) -> Vec<Root> {
    let mut ended = Vec::new();
    for entry in entries.iter_mut().filter(|e| !e.ended) {
        entry.end_at_start();
        let Some(root) = &entry.root else { continue };
        if live(root.pid).is_some_and(|now| root.matches(&now)) {
            end_root(root.pid);
            tracing::info!(
                pid = root.pid,
                session = entry.session,
                exe = ?root.exe,
                "ended an orphaned console left by an earlier daemon"
            );
            ended.push(root.clone());
        }
    }
    ended
}

/// End the console whose root, proven to be the orphan, is `pid`. On Unix the
/// root leads a session, and a job-control shell puts each job in a group of
/// its own inside it, so the session is ended, not only the root's group.
fn end_root(pid: u32) {
    #[cfg(unix)]
    if let Err(error) = ralphy_proc_util::container::ProcessGroup::new(pid).end() {
        tracing::warn!(pid, "ending an orphaned console: {error}");
    }
    #[cfg(windows)]
    ralphy_proc_util::kill_tree_by_pid(pid);
}

/// The process now at `pid`, as a [`Root`], or `None` when its creation time
/// cannot be read.
pub(in crate::session::manager) fn live_root(pid: u32) -> Option<Root> {
    Some(Root {
        pid,
        created: Some(ralphy_proc_util::pid::process_created(pid)?),
        exe: Some(ralphy_proc_util::pid::exe_of_pid(pid)?),
    })
}

impl Session {
    /// The identity of this session's root process, read now.
    pub(in crate::session::manager) fn root(&self) -> Option<Root> {
        let pid = self.pty.as_ref()?.process_id()?;
        Some(live_root(pid).unwrap_or(Root {
            pid,
            created: None,
            exe: ralphy_proc_util::pid::exe_of_pid(pid),
        }))
    }
}
