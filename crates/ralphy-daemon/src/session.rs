//! The workbench session manager (docs/adr/0032 §2): a deep module that turns
//! session verbs — spawn, write, resize, close — into a live PTY child and a
//! byte stream, knowing nothing about the HTTP transport that carries those
//! bytes (the socket bridge lives in `routes/ws_session/bridge.rs`). Keeping it transport-free is
//! what lets it be tested against a helper bin with no socket
//! (`tests/session_roundtrip.rs`) and guarded by `tests/session_transport_free.rs`.
//!
//! The blocking PTY reader is bridged to async the way ADR-0032 prescribes: a
//! `std::thread` drains the master and forwards each chunk over an unbounded
//! channel, so a sync read never blocks the tokio runtime and the send never
//! blocks the reader.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

use crate::child_env::{self, ChildKind};
use anyhow::{Context, Result};
use ralphy_pty::{PtyCommand, PtySession};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

mod containers;
mod evict;
mod manager;
#[cfg(target_os = "linux")]
mod orphans;
mod screen;
mod spec;

pub use crate::auto_sleep::{AutomaticSleep, IdleBlocker};
pub use containers::Containers;
pub use evict::EvictToken;
pub(crate) use manager::end_every_kept_console;
pub(crate) use manager::ShellLeft;
pub(crate) use manager::{Answers, ConsoleUse, ContainerShell, EndShell, IdleEnd, ShellCleanup};
pub use manager::{
    AskFirst, AttachError, Attachment, Blocked, DeactivateError, Deactivation, MainAction,
    RecordClaim, SessionManager, StartPermit, StartPriority, TurnEnd, WriterClaim,
};
pub use spec::{
    claude_console_named, console_cwd, console_name, console_spec, continue_agent_conversation,
    continue_conversation, peer_console_launcher, peer_console_spec, spec_for, spec_with_status,
    Agent, LaunchConversation, SessionSpec,
};
pub(crate) use spec::{fixed_spec, launch_program};

/// A live workbench session: the PTY child, the reader thread draining its
/// output, and the async channel that thread feeds. Drop or [`close`] it to tear
/// the child tree down.
///
/// [`close`]: Session::close
pub struct Session {
    // `Option` so `close` can drop the master (closing the pseudo-terminal): on
    // Windows ConPTY the output pipe only reaches EOF once the master is dropped,
    // not merely when the child dies, so the reader thread would otherwise block
    // forever after a tree kill.
    pty: Option<PtySession>,
    // The PTY input, written by its own thread: a child that does not read its
    // input blocks only that thread, never a caller that holds the session.
    input: Option<Input>,
    // Kept so the thread is owned by the session; it exits on PTY EOF (after a
    // `close` tree-kill + master drop) and is detached on drop.
    _reader: JoinHandle<()>,
    output: Option<UnboundedReceiver<Vec<u8>>>,
    // The child's exit, once a poll saw it before the PTY was closed.
    exit: Option<ralphy_pty::PtyExit>,
    // `None` for a session spawned with no containers.
    contained: Option<containers::Contained>,
}

/// The variable that tells each console's processes their console id.
// ADR-0088 D9.
pub const CONSOLE_ID_ENV: &str = "RALPHY_CONSOLE_ID";

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl Session {
    /// Spawn the child in its PTY and start forwarding its output. The reader
    /// runs on a dedicated `std::thread` (a blocking read must not sit on the
    /// tokio runtime); each chunk is sent non-blocking over the unbounded channel.
    pub fn spawn(spec: SessionSpec) -> Result<Session> {
        Self::start(PtySession::spawn(pty_command(spec))?, None)
    }

    /// [`spawn`](Session::spawn) as console `id`, which its processes read in
    /// [`CONSOLE_ID_ENV`]. With `containers`, the console's first process
    /// enters its container before it can start a child; when it cannot, the
    /// process is ended and the console does not start.
    pub fn spawn_in(
        spec: SessionSpec,
        id: SessionId,
        containers: Option<&Containers>,
    ) -> Result<Session> {
        let cmd = pty_command(spec).env(CONSOLE_ID_ENV, id.to_string());
        let Some(containers) = containers else {
            return Self::start(PtySession::spawn(cmd)?, None);
        };
        let launch = containers.launch(id)?;
        let mut pty = launch.spawn(cmd)?;
        let entered = pty
            .process_id()
            .context("the console's first process has no id")
            .and_then(|pid| launch.enter(pid));
        match entered {
            Ok(contained) => Self::start(pty, Some(contained)),
            Err(e) => {
                if let Err(kill) = pty.kill() {
                    tracing::warn!(error = %kill, "the first process of a refused console");
                }
                Err(e)
            }
        }
    }

    /// Start the input and output threads of a spawned PTY.
    fn start(mut pty: PtySession, contained: Option<containers::Contained>) -> Result<Session> {
        let writer = pty
            .take_writer()
            .context("the new PTY has no input writer")?;
        let input = Input::start(writer).context("starting the console input thread")?;
        let reader = pty.reader()?;
        let (reader_thread, rx) = start_reader(reader);
        Ok(Session {
            pty: Some(pty),
            input: Some(input),
            _reader: reader_thread,
            output: Some(rx),
            exit: None,
            contained,
        })
    }

    /// Take the output receiver. Callable once — the consumer (the WS loop or a
    /// test) owns the receiver so `select!`ing on it does not borrow the session.
    ///
    /// # Panics
    ///
    /// When the output was already taken: it is taken once, by its one reader.
    pub fn take_output(&mut self) -> UnboundedReceiver<Vec<u8>> {
        self.output.take().expect("output receiver taken once")
    }

    /// Feed raw bytes to the child as terminal input. A no-op once closed.
    /// Queues the bytes for the input thread and does not wait for the child
    /// to read them.
    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.input
            .as_ref()
            .map_or(Ok(()), |input| input.send(bytes))
    }

    /// Whether the child has already exited (non-blocking). The pump polls this
    /// so a SELF-exited child ends the session: on Windows `ConPTY` the output pipe
    /// EOFs only when the master is dropped, NOT when the child dies, so the reader
    /// would otherwise never end after a `quit`. A closed session counts as exited.
    /// The exit it sees is kept for [`end`](Session::end).
    pub fn has_exited(&mut self) -> bool {
        if self.exit.is_some() {
            return true;
        }
        match self.pty.as_mut().map(PtySession::try_wait) {
            Some(Ok(status)) => {
                self.exit = status;
                status.is_some()
            }
            Some(Err(_)) | None => true,
        }
    }

    /// How the console ended: `Exited` with its code when a poll saw the
    /// child exit, else `Closed`.
    pub fn end(&self) -> ConsoleEnd {
        match self.exit {
            Some(exit) => ConsoleEnd {
                exit_code: Some(exit.code),
                cause: EndCause::Exited,
            },
            None => ConsoleEnd {
                exit_code: None,
                cause: EndCause::Closed,
            },
        }
    }

    /// Resize the PTY window so the child's TUI reflows. A no-op once closed.
    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        match self.pty.as_ref() {
            Some(pty) => pty.resize(rows, cols),
            None => Ok(()),
        }
    }

    /// Terminate the child's whole process tree and close the PTY. A plain
    /// direct-child kill would leave a grandchild holding the PTY slave open, so
    /// end the console's container, or, with none, kill by pid across the tree;
    /// then drop the master so `ConPTY` (Windows) and
    /// the slave (Unix) both reach EOF, ending the reader thread — its sender
    /// drops and the output channel yields `None`. Idempotent.
    pub fn close(&mut self) {
        let input = self.input.take();
        if let Some(mut pty) = self.pty.take() {
            self.end_tree(&pty);
            // The child may already be gone; its tree was killed above.
            match pty.kill() {
                Ok(()) | Err(_) => {}
            }
            // Explicit for intent; the drop at scope end closes the master.
            drop(pty);
        }
        // After the kill: on Unix, dropping the PTY writer sends `\n` and EOF
        // (portable-pty 0.9 `UnixMasterWriter::drop`), which would submit a
        // half-typed line to a live shell. The input thread ends when its queue
        // closes or its write fails.
        drop(input);
    }
}

impl Session {
    /// The pids of the console's members alive now; an error with no container.
    pub(crate) fn members(&self) -> std::io::Result<Vec<u32>> {
        match &self.contained {
            Some(contained) => contained.container.members(),
            None => Err(std::io::Error::other("the console has no container")),
        }
    }

    /// The console's container, to read outside the session lock.
    pub(crate) fn container(&self) -> Option<Arc<ralphy_proc_util::container::Container>> {
        self.contained.as_ref().map(|c| Arc::clone(&c.container))
    }

    /// The id of the console's first process.
    pub(crate) fn pid(&self) -> Option<u32> {
        self.pty.as_ref()?.process_id()
    }

    /// End every process of the console. Through its container when it has
    /// one, never by a pid read from a list (ADR-0088 D5).
    fn end_tree(&self, pty: &PtySession) {
        match &self.contained {
            Some(contained) => {
                if let Err(e) = contained.container.end() {
                    tracing::warn!(error = %e, "ending the console's container");
                }
            }
            None => {
                if let Some(pid) = pty.process_id() {
                    ralphy_proc_util::kill_tree_by_pid(pid);
                }
            }
        }
    }
}

impl Drop for Session {
    /// Honor the type's contract — dropping a session tears its child tree down —
    /// so a consumer that never calls `close` still cannot leak a process tree.
    /// `close` is idempotent, so an explicit `close()` before drop is harmless.
    fn drop(&mut self) {
        self.close();
    }
}

/// The command that starts `spec` in its PTY, with the environment the
/// daemon gives every console.
fn pty_command(spec: SessionSpec) -> PtyCommand {
    // The same repair the headless runner applies (`program_dir_on_path`),
    // expressed against this builder rather than a `std::process::Command`:
    // a CLI resolved off `PATH` — nvm's global bin, `~/.local/bin` — may need
    // its interpreter from that very directory, since an npm shim's
    // `#!/usr/bin/env node` searches `PATH` and nvm keeps `node` beside the
    // shim. Without it an interactive session dies the moment it starts, on a
    // program the roster just reported as available (#353).
    let program_dir = PathBuf::from(&spec.program)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf);
    // A `PATH` this spec declares is the base — a vendor's own scrub still
    // wins; else the shell environment's, else the daemon's own, which the
    // child would inherit.
    let shell = crate::shell_env::current();
    let path_of = |vars: &[(std::ffi::OsString, std::ffi::OsString)]| {
        vars.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
            .map(|(_, v)| v.clone())
    };
    let base_path = path_of(&spec.env)
        .or_else(|| path_of(&shell))
        .or_else(|| std::env::var_os("PATH"));
    let widened =
        program_dir.and_then(|dir| ralphy_proc_util::path_with_dir(&dir, base_path.as_deref()));

    let mut cmd = PtyCommand::new(spec.program)
        .args(spec.args)
        .cwd(&spec.cwd)
        .size(spec.rows, spec.cols);
    let env = child_env::compose(ChildKind::Terminal, &shell, &spec.env);
    for key in env.removals {
        cmd = cmd.env_remove(key);
    }
    for (k, v) in env.sets {
        cmd = cmd.env(k, v);
    }
    if let Some(path) = widened {
        cmd = cmd.env("PATH", path);
    }
    cmd
}

/// Start the thread that forwards the PTY output to the returned channel. It
/// ends on EOF, on a broken master, or when the receiver is gone.
fn start_reader(mut reader: Box<dyn Read + Send>) -> (JoinHandle<()>, UnboundedReceiver<Vec<u8>>) {
    let (tx, rx): (UnboundedSender<Vec<u8>>, UnboundedReceiver<Vec<u8>>) = unbounded_channel();
    let reader_thread = std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break, // EOF (tree exited) or a broken master
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break; // the consumer went away
                    }
                }
            }
        }
    });
    (reader_thread, rx)
}

/// The input queue of one session and the thread that writes it to the PTY.
/// INVARIANT: the thread holds no session or manager lock. It ends when the
/// queue closes (the session closed) or a write fails (the PTY closed).
struct Input {
    tx: std::sync::mpsc::Sender<Vec<u8>>,
}

impl Input {
    /// Start the writer thread. The queue is unbounded: it holds only what the
    /// one writer typed or pasted, and the size of one browser message limits each
    /// item. A bound would have to block the caller or drop keystrokes.
    fn start(mut writer: Box<dyn std::io::Write + Send>) -> Result<Input> {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("console-input".into())
            .spawn(move || {
                for bytes in rx {
                    if let Err(e) = writer.write_all(&bytes).and_then(|()| writer.flush()) {
                        tracing::debug!(error = %e, "the console input closed");
                        break;
                    }
                }
            })?;
        Ok(Input { tx })
    }

    /// Queue `bytes` for the child. Never waits for the child.
    fn send(&self, bytes: &[u8]) -> Result<()> {
        self.tx
            .send(bytes.to_vec())
            .context("the console input has closed")
    }
}

/// A daemon-owned session id. `u64` fits the codec's `Frame::Terminal { session }`
/// field directly and is monotonic within a daemon lifetime, so ids never collide.
pub type SessionId = u64;

/// The identity of a live session as the UI lists it: which repo and agent, what
/// kind, and when it started. `kind` is `"agent"` for the curated launcher and
/// `"console"` for the free console (issue #167, PRD #157 story 11).
#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionInfo {
    pub id: SessionId,
    pub repo: String,
    pub agent: String,
    pub kind: String,
    pub started_at: u64,
    /// Effective environment when it differs from the hosting daemon.
    pub environment: Option<String>,
    /// The display name the child was launched under, when its vendor takes one
    /// ([`spec_for`] — Claude today, nobody else). Carried here so a REATTACH can
    /// announce the same name a fresh launch did: the bridge has this record and
    /// not the spec.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The worktree NAME the console was spawned in (ADR-0063 §3), `None` for
    /// the primary tree. Announced on every `session-open`, a reattach included.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
    /// The window record the launch named (ADR-0050 amendment 2026-10-04): the
    /// daemon keeps at most one live session per record. `None` for a launch
    /// from an older page, which named none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    /// The console ends with its page: a shell in a container (ADR-0105 D15).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ephemeral: bool,
    /// The agent's own hook-reported state (ADR-0059 §5), rendered at READ
    /// time with the §6 staleness rule; absent for a vendor without hooks,
    /// before the first hook fired, and always on the record as stored —
    /// [`SessionManager::list`]/[`SessionManager::get`] fill it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_state: Option<crate::agent_state::AgentState>,
    /// The console's processes (ADR-0088 D8, D12), filled at read time as
    /// `agent_state` is; `None` for a console with no container.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processes: Option<crate::ProcessSummary>,
    /// Whether the operator can deactivate the console now, filled at read
    /// time; `None` when the console offers no Deactivate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deactivation: Option<Deactivation>,
    /// When the idle-time trigger deactivates the console, or what holds it;
    /// `None` while the trigger is off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic_sleep: Option<AutomaticSleep>,
}

/// Why an attachment ended, as the bridge announces it to the client BEFORE the
/// socket closes (issue #334). The close metadata cannot carry this: a browser
/// reports `1005 / wasClean=false` even for a Close frame the daemon did send,
/// so meaning placed there is meaning lost — the reason travels in a data frame
/// instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// Another client claimed the writer slot; the session lives on elsewhere.
    TakenOver,
    /// The child exited, or the session was closed (which tree-kills it).
    ChildExited,
    /// The daemon itself is going down.
    DaemonShutdown,
}

impl EndReason {
    /// The wire word the client switches on. Fixed vocabulary — three reasons,
    /// no more (issue #334).
    pub fn as_wire(self) -> &'static str {
        match self {
            EndReason::TakenOver => "taken-over",
            EndReason::ChildExited => "child-exited",
            EndReason::DaemonShutdown => "daemon-shutdown",
        }
    }
}

/// Why a console's child is gone. It travels beside the `child-exited`
/// reason, which covers both, so the three reasons stay three (issue #334).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndCause {
    /// The child exited by itself.
    Exited,
    /// The operator closed the console, which kills the child.
    Closed,
}

impl EndCause {
    /// The wire word of the end frame and the audit line.
    pub fn as_wire(self) -> &'static str {
        match self {
            EndCause::Exited => "exited",
            EndCause::Closed => "closed",
        }
    }
}

/// How a console ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleEnd {
    /// The child's exit code; `None` when it did not exit by itself.
    pub exit_code: Option<u32>,
    pub cause: EndCause,
}

impl ConsoleEnd {
    /// The fields the end frame adds to its reason: `cause`, and
    /// `exit_code` when there is one.
    pub fn frame_fields(&self) -> serde_json::Map<String, serde_json::Value> {
        let mut fields = serde_json::Map::new();
        if let Some(code) = self.exit_code {
            fields.insert("exit_code".to_owned(), code.into());
        }
        fields.insert("cause".to_owned(), self.cause.as_wire().into());
        fields
    }
}

#[cfg(test)]
mod tests;
