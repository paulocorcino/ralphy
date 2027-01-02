//! Adapter support: the shared, vendor-neutral machinery every Ralphy **adapter**
//! leans on. This crate owns the mechanical plumbing that is identical by nature
//! across vendors: the **OS-level headless runner** (spawn a child `Command`,
//! drain stdout/stderr without deadlocking, poll to completion-or-timeout, kill on
//! the deadline, collect the captured output), the **one-shot JSON session runner**
//! ([`run_json_session`]), **auth-error** and **usage-limit** detection scaffolds
//! ([`auth_error`], [`detect_limit`], [`scan_json_lines`]), and the
//! **session-file snapshot-diff** helpers ([`session_files_appeared`],
//! [`list_session_files`]). Every one of these takes the vendor-specific part —
//! markers, formats, extensions, schema closures — as a parameter.
//!
//! ## Why this does NOT reopen ADR-0002
//!
//! ADR-0002 states there is "deliberately no shared 'headless runner' that both
//! bend to fit." That prohibition is about a shared **`Outcome`-detection**
//! runner — the semantic completion protocol each vendor must shape itself. This
//! crate extracts **only mechanical plumbing**, which is identical by nature, not
//! by imposition. It owns **no** completion protocol: the headless runner hands
//! back raw, still-separate stdout and stderr; the JSON runner returns whatever
//! the adapter's own validation closure parses; the auth/limit scaffolds return a
//! `bool`/`Option`. The one `Outcome` it produces is [`classify`], the shared
//! signal→`Outcome` ladder of ADR-0023, fed with [`CompletionSignals`] each
//! adapter extracts itself. Every vendor-specific decision (which markers signal
//! auth, which reset-string format to parse) stays in the adapter. This extraction is the
//! mechanical floor *beneath* the seam ADR-0002 protects, not a violation of it.
//! (This rationale is recorded here so a future architecture review does not
//! re-flag the shared crate as an ADR-0002 violation.)
//!
//! The public surface speaks only `std` types ([`std::process::Command`],
//! [`std::time::Duration`], [`std::process::ExitStatus`], [`String`]) — no `portable-pty`,
//! no vendor names. Building the `Command` (binary, flags, env scrub) stays in each
//! adapter, as does slicing the returned [`HeadlessOutput`] into the adapter's own local
//! return shape.

pub mod agent_state;

mod budget;
pub use budget::{issue_deadline, IssueBudget};

mod cleanup;
pub use cleanup::remove_stale_file;

mod classify;
pub use classify::{classify, CompletionSignals};

mod detect;
pub use detect::{auth_error, detect_limit, scan_json_lines};

mod forge_deny;
pub use forge_deny::{denied_forge_writes, DENIED_FORGE_WRITES};

mod json_session;
pub use json_session::{
    run_init_session, run_json_session, run_json_session_held, run_json_session_with_preamble,
    run_text_session, run_text_session_held, run_text_session_with_preamble, strip_bom,
    JsonSession, TextSession,
};

#[cfg(test)]
mod scratch;

#[cfg(any(test, feature = "source-scan"))]
pub mod source_scan;

mod resume;
pub use resume::{plan_is_finalized_for, plan_trailer};

mod scaffold;
pub use scaffold::{run_exec_session, run_plan_session, ExecCfg, PlanCfg};

mod verdict;
pub use verdict::{failed_run_stop, RunFacts, RunStop};

mod session_files;
pub use session_files::{list_session_files, session_files_appeared};

mod sentinel;
pub use sentinel::{
    blocked_reason, done_sentinel, execute_charter, DONE_SENTINEL, EXEC_CHARTER, PLAN_CHARTER,
    PROMPT_EXECUTE,
};

mod assets;
pub use assets::materialize_assets;

mod skills;
pub use skills::{ensure_gitignore_entries, expose_skills, link_or_copy_dir, remove_path, SKILLS};

pub use ralphy_proc_util::{
    find_program, home_dir, home_scoped_path, locate_program, locate_program_with, resolve_program,
};

mod headless;
pub use headless::{
    run_headless, run_headless_logged, run_headless_logged_watched, HeadlessCall, HeadlessOutput,
    HeadlessRun, PromptGate,
};

mod idle;
pub use idle::{IdleWatch, ProgressBeat, IDLE_REAPED_MSG};

mod degraded;
pub use degraded::{DegradedAction, DegradedWatch, API_DEGRADED_MSG, API_RECOVERED_MSG};
