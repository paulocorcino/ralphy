//! The custody record (ADR-0083 D6, amendment 2026-12-17): each console the
//! daemon hosts, with its root process, in `<store>/consoles/custody.json`.
//! At start the daemon ends an orphaned root that matches PID, creation time
//! and executable.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

mod screens;

use super::SessionManager;
use crate::agent_state::conversation::Conversation;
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

/// One console in the record: one entry per desk record (ADR-0083 amendment
/// 2026-12-20). It stays until the operator closes the console; `ended` says
/// its root is gone.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conversation: Option<Conversation>,
    /// The idle time, in minutes, after which the daemon ended the console by
    /// itself; `None` when something else ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    idle_minutes: Option<u32>,
}

/// What the record keeps of one console: where it ran, its agent, and
/// whether its conversation can continue.
pub(super) struct Kept {
    pub(super) repo: String,
    pub(super) agent: String,
    pub(super) checkout: Option<String>,
    pub(super) continues: bool,
    pub(super) idle_minutes: Option<u32>,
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

    /// Add the console `info`, whose root is `root`, in place of the entry its
    /// desk record had.
    pub(super) fn record_spawn(
        &self,
        info: &SessionInfo,
        root: Option<Root>,
        conversation: Option<Conversation>,
    ) {
        let mut entries = self.entries();
        entries.retain(|e| e.record.is_none() || e.record != info.record);
        entries.push(Entry {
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
            conversation,
            idle_minutes: None,
        });
        drop(entries);
        self.write();
    }

    /// Keep `conversation` as the one the console `session` can continue.
    pub(super) fn record_conversation(&self, session: SessionId, conversation: Conversation) {
        let mut entries = self.entries();
        let Some(entry) = entries.iter_mut().find(|e| e.session == session) else {
            return;
        };
        entry.conversation = Some(conversation);
        drop(entries);
        self.write();
    }

    /// What the record keeps of the console of `record`.
    pub(super) fn kept(&self, record: &str) -> Option<Kept> {
        let entries = self.entries();
        let entry = entries
            .iter()
            .find(|e| e.record.as_deref() == Some(record))?;
        Some(Kept {
            repo: entry.repo.clone(),
            agent: entry.agent.clone(),
            checkout: entry.checkout.clone(),
            continues: entry.conversation.as_ref().is_some_and(|c| c.can_continue),
            idle_minutes: entry.idle_minutes,
        })
    }

    /// The conversation the console of `record` can continue in `checkout`, if any.
    fn conversation_to_continue(&self, record: &str, checkout: Option<&str>) -> Option<String> {
        let entries = self.entries();
        let entry = entries
            .iter()
            .find(|e| e.record.as_deref() == Some(record))
            .filter(|e| e.checkout.as_deref() == checkout)?;
        let conversation = entry.conversation.as_ref().filter(|c| c.can_continue)?;
        Some(conversation.id.clone())
    }

    /// `launch` as the record knows it, when the entry of `record` has it.
    pub(super) fn known(&self, record: Option<&str>, launch: Conversation) -> Conversation {
        let entries = self.entries();
        let kept = entries.iter().find(|e| e.record.as_deref() == record);
        kept.and_then(|e| e.conversation.clone())
            .filter(|kept| kept.id == launch.id && launch.can_continue)
            .unwrap_or(launch)
    }

    /// Keep the idle time after which the daemon ends the console `session`.
    /// The next write stores it: the console's end follows.
    pub(super) fn record_idle(&self, session: SessionId, minutes: Option<u32>) {
        let mut entries = self.entries();
        if let Some(entry) = entries.iter_mut().find(|e| e.session == session) {
            entry.idle_minutes = minutes;
        }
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

    /// Remove the inactive console of `record` and its saved screen: the
    /// operator closed it. An entry that is not ended waits for its session's
    /// own close.
    fn forget_record(&self, record: &str) {
        let of_record = |e: &Entry| e.record.as_deref() == Some(record);
        let mut entries = self.entries();
        if entries.iter().any(|e| of_record(e) && !e.ended) {
            return;
        }
        let before = entries.len();
        entries.retain(|e| !of_record(e));
        let changed = entries.len() != before;
        drop(entries);
        self.delete_screen(record);
        if changed {
            self.write();
        }
    }

    /// Keep an ended entry only when its record is in `desk`. Another live
    /// daemon's record is left as it is.
    fn keep_only(&self, desk: &BTreeSet<&str>) {
        if self.writer_alive_elsewhere(live_root).is_some() {
            return;
        }
        let mut entries = self.entries();
        let before = entries.len();
        entries.retain(|e| !e.ended || e.record.as_deref().is_some_and(|r| desk.contains(r)));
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
            daemon: Writer::this_process(),
            boot: ralphy_proc_util::pid::boot_id(),
            consoles: self.entries().clone(),
        };
        if let Err(error) = write_file(path, &file) {
            tracing::warn!(file = %path.display(), "the custody record was not written: {error:#}");
        }
    }

    /// The start-up pass: end each orphaned root that `live` proves is still
    /// the same process, then mark every entry ended. An entry with no desk
    /// record is removed: no window can bring its console back. While the daemon that
    /// wrote the record lives, its consoles are not orphans: the pass ends
    /// nothing and leaves the record as it is.
    pub(super) fn end_orphans_at_start(&self, live: impl Fn(u32) -> Option<Root>) {
        if self.written_in_another_boot() {
            tracing::info!("the system restarted since the custody record was written");
            let mut entries = self.entries();
            entries.iter_mut().for_each(|e| e.ended = true);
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
        let mut entries = self.entries();
        if entries.is_empty() && !self.found_a_file() {
            return;
        }
        end_orphans(&mut entries, live);
        entries.retain(|e| e.record.is_some());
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

impl SessionManager {
    /// Remove the inactive consoles whose desk records `closed` the operator
    /// closed, with their saved screens.
    pub(crate) fn forget_closed(&self, closed: &[String]) {
        for record in closed {
            self.custody.forget_record(record);
        }
    }

    /// The conversation that a launch for the window record `record`
    /// continues in `checkout` (ADR-0083 D21): the record's, when it can continue
    /// and was in the same checkout.
    pub(crate) fn conversation_to_continue(
        &self,
        record: &str,
        checkout: Option<&str>,
    ) -> Option<String> {
        self.custody.conversation_to_continue(record, checkout)
    }

    /// At a daemon start: keep the inactive consoles of the desk at `path`, and
    /// no other. A desk that cannot be read keeps them all.
    pub(crate) fn keep_consoles_of(&self, path: &Path) {
        match crate::desk::load_from(path) {
            Ok(desk) => self
                .custody
                .keep_only(&desk.windows.iter().map(|w| w.id.as_str()).collect()),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "inactive consoles: desk unreadable");
            }
        }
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
