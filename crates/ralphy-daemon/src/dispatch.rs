//! The remote command dispatcher (docs/adr/0032 §2): the closed vocabulary of
//! verbs a browser button can trigger. This is the whole attack surface of
//! remote triggers, kept deliberately narrow:
//!
//! - A remote request names a [`Verb`] by string; [`Verb::from_query`] rejects
//!   everything outside the registry, so no `kill`/`stop` verb and no free text
//!   is reachable. The verb, not the client, chooses the argv.
//! - [`spawn_argv`] composes the argv from the verb plus CLOSED-ENUM params only
//!   (`agent`/`planAgent` via [`crate::session::Agent::from_query`], `branchMode`
//!   via [`BranchMode::from_query`]); any other value yields [`ArgvError`] and
//!   the caller spawns nothing. The program is always the resolved `ralphy` exe
//!   run via `Command::new(exe).args(argv)`, never a shell string.
//!
//! REGISTRY (ADR-0036 §1–2): each [`Verb`] carries an [`EffectClass`]; only
//! `Spawn` verbs reach the CLI, and [`spawn_argv`] is their argv table.
//!
//! TEARDOWN INVARIANT (the inverse of `session`'s): a dispatched run keeps its OWN lifecycle. The
//! daemon must NEVER kill it on shutdown or client disconnect (PRD #157 story 18/20). The
//! [`Child`] handle here is `wait`-only: it has no kill and dropping it does not kill. The
//! teardown arms of the run's relay (`routes::ws_command::stream`) enforce the rest.
//!
//! OUTPUT STREAMING (issue #180): the child's stdout and stderr are merged into one OS pipe
//! ([`Child::take_output`]) that the `spawn` channel streams to the UI log pane. A Rust child
//! ignores `SIGPIPE`, so a daemon crash does not kill it. The duty is on the DAEMON: a live daemon
//! MUST drain the pipe to EOF, so it never fills and stalls the child. The handler's detached
//! drain task does this; its channel to the browser is bounded, and a browser that does not take a
//! frame within the stream's send deadline is given up, so the drain discards.
//!
//! The [`Spawner`]/[`Child`] seam keeps this module unit-testable: a `FakeSpawner` records the argv
//! and returns a preset exit code without touching the OS.

use crate::session::Agent;

mod antigravity;
mod argv;
mod branch_mode;
mod engine;
mod host;
mod registry;
mod spawn;
mod verb;

pub use crate::containers::TargetKind;
pub use antigravity::antigravity_root_argv;
#[cfg(test)]
pub(crate) use argv::LOCAL_ONLY_KEYS;
pub use argv::{
    blob_read_argv, board_argv, branch_argv, branch_list_argv, changes_commit_argv,
    changes_list_argv, changes_paths_argv, config_argv, issue_show_argv, label_argv,
    project_remove_argv, run_stop_argv, spawn_argv, sync_argv, sync_status_argv, worktree_add_argv,
    worktree_list_argv, worktree_remove_argv, ArgvError,
};
pub use branch_mode::BranchMode;
pub use engine::{EngineAction, RemovalAct};
pub(crate) use engine::{EngineTarget, EngineTask};
pub use host::{host_argv, host_password, refresh_token_argv, REPLACE_KEY_ARGV};
pub(crate) use host::{host_update_argv, UpdateStep};
pub use registry::{project_add_argv, valid_git_email, valid_git_name, GIT_IDENTITY_MISSING};
#[cfg(test)]
pub(crate) use spawn::MAX_COLLECT_CHILDREN;
pub use spawn::{collect, collect_apart, dispatch, ralphy_exe, Child, CollectedOutput};
pub(crate) use spawn::{collect_within, spawned, Collected, COLLECT_SLOTS};
pub use spawn::{ProcessSpawner, Spawner, TwoPipeSpawner, REPLY_DEADLINE};
pub use verb::{EffectClass, Verb};

/// The `--agent`/`--plan-agent` CLI flag value for an [`Agent`]. It is owned here
/// so `session::Agent`'s public API does not widen.
pub(crate) fn agent_flag(a: Agent) -> &'static str {
    match a {
        Agent::Antigravity => "antigravity",
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Copilot => "copilot",
        Agent::Grok => "grok",
        Agent::Kimi => "kimi",
        Agent::OpenCode => "opencode",
    }
}

#[cfg(test)]
mod tests;
