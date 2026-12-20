//! The custody record (ADR-0083 D6, amendment 2026-12-17): each console the
//! daemon hosts, with its root process, in `<store>/consoles/custody.json`.
//! At start the daemon ends an orphaned root that matches PID, creation time
//! and executable.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::SessionManager;
use crate::session::screen::{Screen, SCROLLBACK_LINES};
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
    /// Whether `live`, the process now at this PID, is this root: the PID and
    /// the creation time are known and equal, and on Windows the executable too.
    /// On Unix the console launcher `exec`s the agent, which changes the
    /// executable and keeps the PID and the start time.
    fn matches(&self, live: &Root) -> bool {
        let same_exe = cfg!(unix) || (self.exe.is_some() && self.exe == live.exe);
        self.created.is_some() && self.pid == live.pid && self.created == live.created && same_exe
    }
}

/// One console in the record. The entry stays until the operator closes the
/// console (ADR-0083 amendment 2026-11-16) or, once ended, until the next
/// daemon start; `ended` says its root is gone.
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

/// The daemon process that wrote the record, matched by PID and creation time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Writer {
    pid: u32,
    created: u64,
}

impl Writer {
    /// This process, or `None` when its creation time cannot be read.
    fn this_process() -> Option<Self> {
        let pid = std::process::id();
        Some(Self {
            pid,
            created: ralphy_proc_util::pid::process_created(pid)?,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    daemon: Option<Writer>,
    /// The boot the record was written in, where a start time counts from
    /// the boot (Linux); `None` elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boot: Option<String>,
    consoles: Vec<Entry>,
}

const VERSION: u32 = 1;

/// The custody record of one manager; with no path it keeps nothing on disk.
#[derive(Debug, Default)]
pub(super) struct Custody {
    path: Option<PathBuf>,
    writer: Option<Writer>,
    boot: Option<String>,
    consoles: Mutex<Vec<Entry>>,
}

impl Custody {
    /// The record at `path`. A file that does not parse is renamed to
    /// `custody.json.bad`, and the record starts empty.
    pub(super) fn load(path: PathBuf) -> Self {
        let (writer, boot, consoles) =
            read_file(&path).map_or((None, None, Vec::new()), |f| (f.daemon, f.boot, f.consoles));
        Self {
            path: Some(path),
            writer,
            boot,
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

    /// Remove the console `session` and its saved screen: the operator closed it.
    pub(super) fn forget(&self, session: SessionId) {
        let mut entries = self.entries();
        let records: Vec<String> = entries
            .iter()
            .filter(|e| e.session == session)
            .filter_map(|e| e.record.clone())
            .collect();
        let before = entries.len();
        entries.retain(|e| e.session != session);
        let changed = entries.len() != before;
        drop(entries);
        for record in &records {
            self.delete_screen(record);
        }
        if changed {
            self.write();
        }
    }

    fn delete_screen(&self, record: &str) {
        let Some(path) = self.screen_path(record) else {
            return;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(file = %path.display(), "a saved screen was not deleted: {error}");
            }
        }
    }

    /// `<consoles>/<record>.screen`, or `None` without a path on disk or for a
    /// record id that is not a plain file name.
    fn screen_path(&self, record: &str) -> Option<PathBuf> {
        let plain = !record.is_empty()
            && record.len() <= 128
            && record
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        let dir = self.path.as_deref()?.parent()?;
        plain.then(|| dir.join(format!("{record}.screen")))
    }

    /// Save each screen of `screens`, a session with its record, beside the
    /// record, mark its entry `screen`, then write the record once.
    pub(super) fn save_screens(&self, screens: &[(SessionId, String, Vec<u8>)]) {
        let mut saved = Vec::new();
        for (session, record, bytes) in screens {
            let Some(path) = self.screen_path(record) else {
                continue;
            };
            match write_in_folder(&path, bytes) {
                Ok(()) => saved.push(*session),
                Err(error) => tracing::warn!(
                    file = %path.display(),
                    "a console screen was not saved: {error:#}"
                ),
            }
        }
        for entry in self.entries().iter_mut() {
            entry.screen |= saved.contains(&entry.session);
        }
        self.write();
    }

    /// The text of the screen saved for `record`, or `None` when none was.
    pub(super) fn saved_screen_text(&self, record: &str) -> Option<String> {
        let path = self.screen_path(record)?;
        match std::fs::read(&path) {
            Ok(bytes) => screen_text(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                tracing::warn!(file = %path.display(), "a saved screen is unreadable: {error}");
                None
            }
        }
    }
    /// Write the whole record. A failure is logged: the consoles keep running.
    pub(super) fn write(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let file = File {
            version: VERSION,
            daemon: Writer::this_process(),
            boot: ralphy_proc_util::pid::boot_id(),
            consoles: self.entries().clone(),
        };
        if let Err(error) = write_file(path, &file) {
            tracing::warn!(file = %path.display(), "the custody record was not written: {error:#}");
        }
    }

    /// The start-up pass: end each orphaned root that `live` proves is still
    /// the same process, then keep only the entries that are not ended. While the daemon that
    /// wrote the record lives, its consoles are not orphans: the pass ends
    /// nothing and leaves the record as it is.
    pub(super) fn end_orphans_at_start(&self, live: impl Fn(u32) -> Option<Root>) {
        if self.written_in_another_boot() {
            tracing::info!("the system restarted since the custody record was written");
            self.entries().clear();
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
        let mut entries = self.entries();
        if entries.is_empty() && !self.found_a_file() {
            return;
        }
        end_orphans(&mut entries, live);
        entries.retain(|e| !e.ended);
        drop(entries);
        self.write();
    }

    /// The writer of the record, when it is another process that `live` shows
    /// with the same PID and creation time.
    fn writer_alive_elsewhere(&self, live: impl Fn(u32) -> Option<Root>) -> Option<Writer> {
        let writer = self.writer.filter(|w| Some(*w) != Writer::this_process())?;
        let now = live(writer.pid)?;
        (now.created == Some(writer.created)).then_some(writer)
    }

    /// Whether the record names a boot that is not this one: then none of its
    /// processes lives, and a PID with the same start time is another process.
    fn written_in_another_boot(&self) -> bool {
        self.boot
            .as_ref()
            .is_some_and(|boot| Some(boot) != ralphy_proc_util::pid::boot_id().as_ref())
    }

    /// Whether the start found a record on disk, whole or set aside.
    fn found_a_file(&self) -> bool {
        self.path
            .as_ref()
            .is_some_and(|p| p.exists() || p.with_extension("json.bad").exists())
    }
}

/// A saved screen: its size as `<rows> <cols>` on the first line, then its
/// snapshot, which rebuilds the screen in a fresh terminal of that size.
fn screen_file(screen: &mut Screen) -> Vec<u8> {
    let (rows, cols) = screen.size();
    let mut bytes = format!("{rows} {cols}\n").into_bytes();
    bytes.extend(screen.snapshot());
    bytes
}

/// The text of a [`screen_file`], rendered through a fresh screen of its size.
fn screen_text(bytes: &[u8]) -> Option<String> {
    let newline = bytes.iter().position(|&b| b == b'\n')?;
    let (head, snapshot) = bytes.split_at(newline);
    let head = std::str::from_utf8(head).ok()?;
    let (rows, cols) = head.split_once(' ')?;
    let mut screen = Screen::new(rows.parse().ok()?, cols.parse().ok()?, SCROLLBACK_LINES);
    screen.feed(snapshot.get(1..)?);
    Some(screen.text())
}

impl SessionManager {
    /// Save the screen of every live console that has a window record into
    /// the custody record (ADR-0083 D6): the first step of a clean stop.
    pub(crate) fn save_screens(&self) {
        let sessions: Vec<_> = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        let mut screens = Vec::new();
        for managed in sessions {
            let Some(record) = managed.info.record.clone() else {
                continue;
            };
            let mut kept = managed.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(bytes) = kept.on_screen(screen_file) {
                screens.push((managed.info.id, record, bytes));
            }
        }
        self.custody.save_screens(&screens);
    }

    /// The text of the screen saved for the window record `record`, if any.
    pub(crate) fn saved_screen_text(&self, record: &str) -> Option<String> {
        self.custody.saved_screen_text(record)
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
pub(super) fn live_root(pid: u32) -> Option<Root> {
    Some(Root {
        pid,
        created: Some(ralphy_proc_util::pid::process_created(pid)?),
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

fn read_file(path: &Path) -> Option<File> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::warn!(file = %path.display(), "the custody record is unreadable: {error}");
            return None;
        }
    };
    match serde_json::from_str::<File>(&text) {
        Ok(file) => Some(file),
        Err(error) => {
            set_aside(path, &error);
            None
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

/// Write `bytes` to `path` in the consoles folder, which is made first.
fn write_in_folder(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use anyhow::Context;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).context("creating the consoles folder")?;
    }
    crate::owner_only::write_owner_only(path, bytes)
}

fn write_file(path: &Path, file: &File) -> anyhow::Result<()> {
    use anyhow::Context;
    let bytes = serde_json::to_vec_pretty(file).context("encoding the custody record")?;
    write_in_folder(path, &bytes)
}

#[cfg(test)]
mod tests;
