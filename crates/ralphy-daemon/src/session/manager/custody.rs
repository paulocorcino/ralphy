//! The custody record (ADR-0083 D6, amendment 2026-12-17): each console the
//! daemon hosts, with its root process, in `<store>/consoles/custody.json`.
//! At start the daemon ends an orphaned root that matches PID, creation time
//! and executable.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::session::{Session, SessionId, SessionInfo};

/// The identity of a console's root process. A value that cannot be read is
/// `None`, and an entry with a `None` never matches a live process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Root {
    pid: u32,
    created: Option<u64>,
    exe: Option<PathBuf>,
}

impl Root {
    /// Whether `live`, the process now at this PID, is this root: all three
    /// values are known and equal.
    fn matches(&self, live: &Root) -> bool {
        self.created.is_some() && self.exe.is_some() && self == live
    }
}

/// One console in the record. The entry stays until the operator closes the
/// console (ADR-0083 amendment 2026-11-16); `ended` says its root is gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    record: Option<String>,
    session: SessionId,
    repo: String,
    agent: String,
    kind: String,
    checkout: Option<String>,
    environment: Option<String>,
    root: Option<Root>,
    screen: bool,
    #[serde(default)]
    ended: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct File {
    version: u32,
    consoles: Vec<Entry>,
}

const VERSION: u32 = 1;

/// The custody record of one manager; with no path it keeps nothing on disk.
#[derive(Debug, Default)]
pub(super) struct Custody {
    path: Option<PathBuf>,
    consoles: Mutex<Vec<Entry>>,
}

impl Custody {
    /// The record at `path`. A file that does not parse is renamed to
    /// `custody.json.bad`, and the record starts empty.
    pub(super) fn load(path: PathBuf) -> Self {
        let consoles = read_entries(&path);
        Self {
            path: Some(path),
            consoles: Mutex::new(consoles),
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.consoles.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Add the console `info`, whose root is `root`.
    pub(super) fn record_spawn(&self, info: &SessionInfo, root: Option<Root>) {
        self.entries().push(Entry {
            record: info.record.clone(),
            session: info.id,
            repo: info.repo.clone(),
            agent: info.agent.clone(),
            kind: info.kind.clone(),
            checkout: info.checkout.clone(),
            environment: info.environment.clone(),
            root,
            screen: false,
            ended: false,
        });
        self.write();
    }

    /// Mark the console `session` ended; its entry stays.
    pub(super) fn record_end(&self, session: SessionId) {
        let mut entries = self.entries();
        let Some(entry) = entries.iter_mut().find(|e| e.session == session) else {
            return;
        };
        entry.ended = true;
        drop(entries);
        self.write();
    }

    /// Remove the console `session`: the operator closed it.
    pub(super) fn forget(&self, session: SessionId) {
        let mut entries = self.entries();
        let before = entries.len();
        entries.retain(|e| e.session != session);
        let changed = entries.len() != before;
        drop(entries);
        if changed {
            self.write();
        }
    }

    /// Write the whole record. A failure is logged: the consoles keep running.
    pub(super) fn write(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let file = File {
            version: VERSION,
            consoles: self.entries().clone(),
        };
        if let Err(error) = write_file(path, &file) {
            tracing::warn!(file = %path.display(), "the custody record was not written: {error:#}");
        }
    }

    /// The start-up pass: end each orphaned root that `live` proves is still
    /// the same process, and mark every entry ended.
    pub(super) fn end_orphans_at_start(&self, live: impl Fn(u32) -> Option<Root>) {
        end_orphans(&mut self.entries(), live);
        self.write();
    }
}

/// End the tree of each entry whose root `live` reports with the same PID,
/// creation time and executable, with one log line each; mark every entry
/// ended. Returns the roots it ended.
pub(super) fn end_orphans(entries: &mut [Entry], live: impl Fn(u32) -> Option<Root>) -> Vec<Root> {
    let mut ended = Vec::new();
    for entry in entries.iter_mut().filter(|e| !e.ended) {
        entry.ended = true;
        let Some(root) = &entry.root else { continue };
        if live(root.pid).is_some_and(|now| root.matches(&now)) {
            ralphy_proc_util::kill_tree_by_pid(root.pid);
            tracing::info!(
                pid = root.pid,
                session = entry.session,
                "ended an orphaned console left by an earlier daemon"
            );
            ended.push(root.clone());
        }
    }
    ended
}

/// The process now at `pid`, as a [`Root`]. On Unix the creation time is not
/// read, so nothing matches and the pass ends nothing.
pub(super) fn live_root(pid: u32) -> Option<Root> {
    #[cfg(windows)]
    let created = ralphy_proc_util::pid::process_created(pid);
    #[cfg(not(windows))]
    let created = None;
    Some(Root {
        pid,
        created: Some(created?),
        exe: Some(ralphy_proc_util::pid::exe_of_pid(pid)?),
    })
}

impl Session {
    /// The identity of this session's root process, read now.
    pub(super) fn root(&self) -> Option<Root> {
        let pid = self.pty.as_ref()?.process_id()?;
        Some(live_root(pid).unwrap_or(Root {
            pid,
            created: None,
            exe: ralphy_proc_util::pid::exe_of_pid(pid),
        }))
    }
}

fn read_entries(path: &Path) -> Vec<Entry> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            tracing::warn!(file = %path.display(), "the custody record is unreadable: {error}");
            return Vec::new();
        }
    };
    match serde_json::from_str::<File>(&text) {
        Ok(file) => file.consoles,
        Err(error) => {
            set_aside(path, &error);
            Vec::new()
        }
    }
}

fn set_aside(path: &Path, error: &serde_json::Error) {
    let bad = path.with_extension("json.bad");
    match std::fs::rename(path, &bad) {
        Ok(()) => tracing::warn!(
            file = %bad.display(),
            "the custody record does not parse and was set aside: {error}"
        ),
        Err(rename) => tracing::warn!(
            file = %path.display(),
            "the custody record does not parse ({error}) and was not set aside: {rename}"
        ),
    }
}

fn write_file(path: &Path, file: &File) -> anyhow::Result<()> {
    use anyhow::Context;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("creating the consoles folder")?;
    }
    let bytes = serde_json::to_vec_pretty(file).context("encoding the custody record")?;
    crate::owner_only::write_owner_only(path, &bytes)
}

#[cfg(test)]
mod tests;
