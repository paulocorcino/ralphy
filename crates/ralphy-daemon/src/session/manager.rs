//! The session table (the tmux model, #166): spawn, attach, watch, list and
//! close the daemon-owned sessions, and pump each child's bytes to its
//! subscribers.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::Result;
use tokio::sync::broadcast;

use super::screen;
use super::{EndReason, EvictToken, Session, SessionId, SessionInfo};
use crate::auto_sleep::AutoSleep;
use crate::process_registry::{survey::Survey, Registry};

mod agent_status;
mod attach;
mod attachment;
mod console_use;
mod custody;
mod deactivate;
mod ephemeral;
mod id_seq;
mod kept;
mod main_action;
mod members;
mod pump;
mod query;
mod record;
mod spawn;
mod start_queue;
mod unattended;
mod worktree_origin;
use agent_status::AgentStatus;
pub use agent_status::TurnEnd;
pub use attachment::{AttachError, Attachment, WriterClaim};
pub(crate) use console_use::ConsoleUse;
pub(crate) use custody::end_every_kept_console;
use custody::Custody;
pub(crate) use deactivate::IdleEnd;
pub use deactivate::{AskFirst, Blocked, DeactivateError, Deactivation};
pub(crate) use ephemeral::{Answers, ContainerShell, EndShell, ShellCleanup, ShellLeft};
use ephemeral::{Ephemeral, Shells};
use id_seq::IdSeq;
#[cfg(test)]
use kept::publish;
use kept::{replay_and_subscribe, KeptOutput, Subscribed};
pub use main_action::MainAction;
pub use record::RecordClaim;
use start_queue::StartQueue;
pub use start_queue::{StartPermit, StartPriority};

/// Broadcast capacity (chunks) of the live fan-out: a slow attach lags, never blocks the pump.
const BROADCAST_CAP: usize = 1024;

/// A session the daemon owns (the tmux model): the PTY child plus the machinery
/// that lets a client detach and reattach. `kept` is the ring and the screen; `tx`
/// fans live output out to every attachment; `attached` is the single writer
/// (`None` when detached), `watchers` the read-only clients.
struct ManagedSession {
    info: SessionInfo,
    session: Mutex<Session>,
    kept: Mutex<KeptOutput>,
    tx: broadcast::Sender<Arc<[u8]>>,
    attached: Mutex<Option<Writer>>,
    watchers: Mutex<Vec<Arc<EvictToken>>>,
    /// The hooks' files and the reader of the status one (ADR-0059 §5);
    /// `None` for a child without hooks. The pump's tick reads it — the
    /// session's own task, so it dies with the PTY.
    status: Option<StatusTail>,
    /// The agent state, the silence rule's clocks and the turn count, behind
    /// one lock. Read the status lines before taking it (see
    /// [`AgentStatus`]).
    agent_status: Mutex<AgentStatus>,
    /// The replies the writer has not sent yet ([`ManagedSession::answer`]).
    unanswered: Mutex<Vec<u8>>,
    /// `true` from the first output chunk on; a start permit waits on it.
    started: tokio::sync::watch::Sender<bool>,
    /// The registry that keeps this console's processes; `None` with no container.
    registry: Option<Arc<Registry>>,
    /// `Some` for a shell in a container.
    ephemeral: Option<Ephemeral>,
}

/// Who holds the writer slot: the bridge's eviction token, and the holder the
/// client named when it claimed the slot, if any (ADR-0051 §9 amendment
/// 2026-09-22) — the one identity a reattach may reclaim the slot as — with
/// the attempt number of that claim (ADR-0079 D7).
struct Writer {
    token: Arc<EvictToken>,
    holder: Option<String>,
    attempt: Option<u64>,
}

struct StatusTail {
    files: crate::agent_state::StatusFiles,
    tail: Mutex<crate::agent_state::Tail>,
    /// The open conversations of a Grok Build window.
    open: Option<Mutex<crate::agent_state::grok::OpenSessions>>,
}

impl ManagedSession {
    /// The identity as the UI lists it, with the agent state rendered at
    /// `now` (§6 staleness). `now` is a parameter so the rule is testable
    /// through [`SessionManager::list_at`] without waiting 45 minutes.
    fn info_at(&self, now: SystemTime) -> SessionInfo {
        let mut info = self.info.clone();
        let status = self
            .agent_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        info.agent_state = status.shown_at(now);
        let left = status.at_an_end();
        drop(status);
        info.processes = self.registry.as_ref().and_then(|r| r.summary(self.info.id));
        info.deactivation = deactivate::deactivation(&info, *self.started.borrow(), left);
        info
    }

    /// Feed raw bytes to the child as terminal input. The session lock is held
    /// only to queue the bytes. The operator's input starts the silence clock
    /// (a reply the terminal sent by itself does not) and ends the permission
    /// `waiting` of a vendor that sends no grant event (ADR-0085 D7.5).
    fn write(&self, bytes: &[u8]) -> Result<()> {
        self.writer_answers();
        if !bytes.is_empty() && !crate::agent_state::is_terminal_report(bytes) {
            self.agent_status
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .on_input(SystemTime::now(), bytes);
        }
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(bytes)
    }

    /// Resize the PTY window and the screen to the same clamped size
    /// (ADR-0079 D3). The screen is resized only when the PTY accepted it.
    ///
    /// LOCK ORDER: `kept`, then `session`. This is the one place that holds
    /// both; every other path takes one alone, so the order cannot deadlock.
    /// `kept` is held across both resizes, so output at the new size (`ConPTY`
    /// repaints at once) reaches the screen after its resize, and two racing
    /// resizes leave the PTY and the screen at the same size.
    fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        let (rows, cols) = screen::clamp_size(rows, cols);
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .resize(rows, cols)?;
        kept.resize(rows, cols);
        drop(kept);
        Ok(())
    }
}

/// The daemon's set of live sessions (docs/adr/0032 §2, issue #166). Sessions
/// belong to the manager, not to any connection: a disconnect detaches, never
/// closes. Each pump holds a `Weak` clone so a finished child removes itself.
pub struct SessionManager {
    sessions: Mutex<BTreeMap<SessionId, Arc<ManagedSession>>>,
    ids: Mutex<IdSeq>,
    /// One message each time the list changes: a session starts or ends, or
    /// its agent state changes. The presence socket relays it as
    /// `sessions.dirty` (ADR-0070 D2 event 1).
    changes: broadcast::Sender<()>,
    /// One gate per window record a launch is running for (ADR-0050 amendment
    /// 2026-10-04). An entry lives while a launch holds or waits on it.
    records: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Where each console's end is written (ADR-0074); `None` writes nothing.
    audit: Option<Arc<crate::audit::Audit>>,
    /// The one queue every console start waits in (ADR-0083 D12).
    starts: StartQueue,
    /// Each console this daemon hosts, with its root process (ADR-0083 D6).
    custody: Custody,
    /// The container each console starts in; `None` starts it in none.
    containers: Option<super::Containers>,
    /// The processes of each console that has a container (ADR-0088 D1).
    registry: Arc<Registry>,
    /// The observe-only survey of the consoles, while the operator turns it on.
    survey: Survey,
    /// The idle-time trigger, while the operator turns it on.
    auto_sleep: AutoSleep,
    shells: Shells,
    /// Whether the daemon was asked to stop.
    stopping: AtomicBool,
}

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionManager").finish_non_exhaustive()
    }
}

/// Capacity of [`SessionManager::subscribe_changes`]. A receiver that lags
/// reads the list again once, so a small buffer loses nothing.
const CHANGES_CAP: usize = 32;

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    /// A manager whose ids start at 1 and are not recorded anywhere.
    pub fn new() -> Self {
        Self::with_ids(IdSeq {
            last: 0,
            file: None,
        })
    }

    /// A manager whose ids continue past the last one recorded in `file`, and
    /// record each new one there (see `IdSeq`).
    /// The custody record is kept beside `file`, in `consoles/custody.json`,
    /// and its orphans are ended now.
    pub fn continuing(file: PathBuf) -> Self {
        let custody = Custody::load(file.with_file_name("consoles").join("custody.json"));
        custody.end_orphans_at_start(custody::live_root);
        Self {
            custody,
            ..Self::with_ids(IdSeq::continuing(file))
        }
    }

    fn with_ids(ids: IdSeq) -> Self {
        Self {
            sessions: Mutex::new(BTreeMap::new()),
            ids: Mutex::new(ids),
            changes: broadcast::channel(CHANGES_CAP).0,
            records: Mutex::new(HashMap::new()),
            audit: None,
            starts: StartQueue::default(),
            custody: Custody::default(),
            containers: None,
            registry: Arc::default(),
            survey: Survey::default(),
            auto_sleep: AutoSleep::default(),
            shells: Shells::default(),
            stopping: AtomicBool::new(false),
        }
    }

    /// The daemon was asked to stop: from now on, a console that ends stays
    /// active in the custody record (ADR-0083 amendment 2026-12-28).
    pub(crate) fn begin_stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.settle_start();
    }

    fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    /// The same manager, whose consoles start through `launcher` (the
    /// `ralphy` binary) in a container each. When this platform's containers
    /// cannot be made, the error is logged and the consoles start in none.
    #[must_use]
    pub fn with_launcher(mut self, launcher: PathBuf) -> Self {
        match super::Containers::detect(launcher) {
            Ok(containers) => {
                crate::process_registry::start_resync(Arc::downgrade(&self.registry));
                #[cfg(windows)]
                crate::process_registry::start_job_reader(
                    containers.job_port(),
                    Arc::downgrade(&self.registry),
                );
                self.containers = Some(containers);
            }
            Err(e) => tracing::error!(error = %format!("{e:#}"), "consoles start in no container"),
        }
        self
    }

    /// The mode of the containers consoles start in; `None` when they start in none.
    pub(crate) fn container_mode(&self) -> Option<ralphy_proc_util::container::ContainerMode> {
        self.containers.as_ref().map(super::Containers::mode)
    }

    /// The registry of the processes of each console.
    pub(crate) fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// The observe-only survey of the consoles.
    pub(crate) fn survey(&self) -> &Survey {
        &self.survey
    }

    pub(crate) fn auto_sleep(&self) -> &AutoSleep {
        &self.auto_sleep
    }

    /// A receiver that gets one message each time the session list, or a
    /// session's agent state, changes.
    pub fn subscribe_changes(&self) -> broadcast::Receiver<()> {
        self.changes.subscribe()
    }

    fn issue_id(&self) -> SessionId {
        self.ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .next()
    }

    /// Close a session: remove it from the map, evict every attached client
    /// (writer AND watchers), and tree-kill the child (the pump then reaches EOF
    /// and self-removes, a no-op). Returns whether the id existed. Idempotent.
    /// The reason is `ChildExited`: the client's vocabulary is fixed at three
    /// (issue #334).
    pub fn close(&self, id: SessionId) -> bool {
        let sess = {
            let mut map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(sess) = map.remove(&id) else {
                return false;
            };
            // Evicted UNDER the `sessions` lock — see `attach`'s REGISTRATION
            // INVARIANT: an attachment registered after this point would never be
            // told the session ended.
            tell_ended(&sess);
            sess
        };
        sess.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .close();
        // The record keeps a shell in a container until its cleanup.
        if sess.ephemeral.is_none() {
            self.custody.forget(id);
        }
        notify(&self.changes);
        true
    }
}

/// Tell the subscribers the session list changed. With no subscriber there is
/// nothing to tell: the next tab that opens reads the list anyway.
fn notify(changes: &broadcast::Sender<()>) {
    if changes.send(()).is_err() {
        // No subscriber: nothing to tell.
    }
}

/// Tell the clients of `sess` that it ended. Those of a shell in a container are
/// told after its cleanup ([`ephemeral::finish`]).
fn tell_ended(sess: &ManagedSession) {
    if sess.ephemeral.is_none() {
        evict_all(sess, EndReason::ChildExited);
    }
}

/// Fire every token attached to this session — the single writer and each
/// watcher — with the same reason. Both lists, because a watcher that is never
/// told the session ended would sit on a dead socket forever.
fn evict_all(sess: &ManagedSession, reason: EndReason) {
    if let Some(writer) = sess
        .attached
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        writer.token.fire(reason);
    }
    for watcher in sess
        .watchers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
    {
        watcher.fire(reason);
    }
}

#[cfg(test)]
mod tests;
