//! The custody record (ADR-0083 D6, amendment 2026-12-17): each console the
//! daemon hosts, with its root process, in `<store>/consoles/custody.json`.
//! At start the daemon ends an orphaned root that matches PID, creation time
//! and executable.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

mod orphans;
mod screens;
mod shells;
mod starts;

#[cfg(test)]
use orphans::end_orphans;
pub(super) use orphans::{live_root, Root};

use super::{ContainerShell, SessionManager};
use crate::agent_state::conversation::Conversation;
use crate::session::{SessionId, SessionInfo};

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
    /// The console was active when the daemon stopped, and the daemon still has
    /// to start it (ADR-0083 amendment 2026-12-28).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    to_start: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conversation: Option<Conversation>,
    /// The idle time, in minutes, after which the daemon ended the console by
    /// itself; `None` when something else ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    idle_minutes: Option<u32>,
    /// The shell in a container that the console is, until its processes there
    /// are gone (ADR-0105 D15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shell: Option<ContainerShell>,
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
    /// The last starts of the daemon that did not settle, one after the other.
    #[serde(default)]
    unsettled_starts: u32,
    consoles: Vec<Entry>,
}

const VERSION: u32 = 1;

/// The custody record of one manager; with no path it keeps nothing on disk.
#[derive(Debug, Default)]
pub(super) struct Custody {
    path: Option<PathBuf>,
    writer: Option<Writer>,
    boot: Option<String>,
    starts: starts::Starts,
    consoles: Mutex<Vec<Entry>>,
}

impl Custody {
    /// The record at `path`. A file that does not parse is renamed to
    /// `custody.json.bad`, and the record starts empty.
    pub(super) fn load(path: PathBuf) -> Self {
        let mut custody = Self::default();
        if let Some(file) = read_file(&path) {
            custody.writer = file.daemon;
            custody.boot = file.boot;
            custody.starts = starts::Starts::after(file.unsettled_starts);
            custody.consoles = Mutex::new(file.consoles);
        }
        custody.path = Some(path);
        custody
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
        let shell = shells::take_noted(&mut entries, info.id);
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
            to_start: false,
            conversation,
            idle_minutes: None,
            shell,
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
        entries.retain(|e| {
            let on_desk = e.record.as_deref().is_some_and(|r| desk.contains(r));
            !e.ended || on_desk || e.shell.is_some()
        });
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
            unsettled_starts: self.starts.unsettled(),
            consoles: self.entries().clone(),
        };
        if let Err(error) = write_file(path, &file) {
            tracing::warn!(file = %path.display(), "the custody record was not written: {error:#}");
        }
    }

    /// The writer of the record, when it is another process that `live` shows
    /// with the same PID and creation time.
    fn writer_alive_elsewhere(&self, live: impl Fn(u32) -> Option<Root>) -> Option<Writer> {
        let writer = self.writer.filter(|w| Some(*w) != Writer::this_process())?;
        let now = live(writer.pid)?;
        (now.created == Some(writer.created)).then_some(writer)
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
