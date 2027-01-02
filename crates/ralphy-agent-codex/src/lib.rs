//! The Codex CLI adapter: drives `codex exec` behind the core [`Agent`] contract.
//! Everything Codex-specific — the binary, the model and reasoning-effort flags,
//! the headless invocation, and the signal→[`ralphy_core::Outcome`] mapping — is confined here.
//! See docs/adr/0004.
//!
//! Unlike the Claude adapter (a live PTY session with a Stop-hook flag file),
//! Codex needs no interactive session: `plan` and `execute` both run headless
//! `codex exec` with the prompt piped on stdin, and completion is detected from
//! Codex-native signals — the `RALPHY_DONE_EXIT`/`RALPHY_BLOCKED_EXIT` sentinels
//! in the `-o` final-message file, the process exit code, and a HEAD-diff commit
//! check — mapped onto the same core [`ralphy_core::Outcome`].
// D7 of the lint plan: production code here parses outside data; indexing must not panic.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]
#![cfg_attr(
    test,
    expect(
        clippy::disallowed_methods,
        reason = "nextest runs each test in its own process, so a test may change its environment"
    )
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use ralphy_adapter_support::{
    execute_charter, list_session_files, run_exec_session, run_plan_session, ExecCfg, IssueBudget,
    PlanCfg,
};
use ralphy_core::{git, plan, Agent, Execution, Issue, Plan, PlanLimit, Workspace};
use tracing::info;

mod auth;
mod command;
mod forge_rules;
mod outcome;
mod quota;
mod skills;
mod status;
mod tasks;
mod usage;
/// `codex exec -i <FILE>` attaches images to the initial prompt, so the triage
/// session delivers fetched screenshots by argv path (ADR-0025 §4).
pub const ACCEPTS_IMAGES: bool = true;

pub use auth::usage_limit;
use auth::{codex_reset, is_codex_auth_error, is_codex_limit_text, CODEX_AUTH_ERROR_MSG};
use command::{
    build_codex_command, codex_config_model, recommended_tier, tier_to_model_effort, StatusHooks,
    CODEX_MODEL_SOL, DEFAULT_CODEX_EFFORT,
};
use forge_rules::install_forge_rules;
use outcome::classify_codex_outcome;
pub use quota::read_quota;
use ralphy_adapter_support::remove_stale_file;
use skills::materialize_codex_skills;
pub use tasks::{consolidate_knowledge, diagnose_repo, draft_issues, triage_issues};
use usage::{
    codex_sessions_dir, fold_execute_rollout_usage, fold_plan_rollout_usage, rollout_session_id,
};

/// The Codex planning prompt, embedded so the binary is self-contained as a global
/// tool. A variant of `prompt.plan.md` that emits a vendor-neutral
/// `low|medium|high|xhigh` complexity tier (routed to the executor model+effort,
/// ADR-0004 Amendments 2026-07-10 and 2026-07-24) instead of a Claude model name.
/// Copied to
/// `.ralphy/plan-charter.md` for the live session to read; only a one-line
/// pointer is piped on stdin. Single source of truth lives at `assets/prompts/`.
const PROMPT_PLAN_CODEX: &str = include_str!("../../../assets/prompts/prompt.plan.codex.md");

/// Drives the `codex` CLI. `model` is the operator override (else the user's
/// Codex config, else the tier-routed family table); `plan_effort`/`exec_effort`
/// are the operator's resolved Effort words (default `medium` when unset);
/// `run_dir` is where the captured logs live; `max_minutes_per_issue` is the
/// per-issue wall budget, clamped to `run_deadline` when the run carries a
/// global deadline.
pub struct CodexAgent {
    model: Option<String>,
    plan_effort: Option<String>,
    exec_effort: Option<String>,
    run_dir: PathBuf,
    budget: IssueBudget,
    #[cfg(test)]
    run_hook: Option<
        std::sync::Arc<dyn Fn() -> Result<ralphy_adapter_support::HeadlessRun> + Send + Sync>,
    >,
}

// By hand: the test-only `run_hook` is a closure, which has no `Debug`.
impl std::fmt::Debug for CodexAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodexAgent")
            .field("model", &self.model)
            .field("plan_effort", &self.plan_effort)
            .field("exec_effort", &self.exec_effort)
            .field("run_dir", &self.run_dir)
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

impl CodexAgent {
    pub fn new(model: Option<String>, run_dir: PathBuf) -> Self {
        Self {
            model,
            plan_effort: None,
            exec_effort: None,
            run_dir,
            budget: IssueBudget::new(ralphy_core::DEFAULT_MAX_MINUTES_PER_ISSUE),
            #[cfg(test)]
            run_hook: None,
        }
    }

    #[cfg(test)]
    fn with_run_hook(
        mut self,
        hook: impl Fn() -> Result<ralphy_adapter_support::HeadlessRun> + Send + Sync + 'static,
    ) -> Self {
        self.run_hook = Some(std::sync::Arc::new(hook));
        self
    }

    /// Set the planning-phase reasoning effort (`model_reasoning_effort`).
    /// `None` keeps the vendor default (`DEFAULT_CODEX_EFFORT`).
    #[must_use]
    pub fn with_plan_effort(mut self, effort: Option<String>) -> Self {
        self.plan_effort = effort;
        self
    }

    /// Set the execution-phase reasoning effort (`model_reasoning_effort`).
    /// `None` keeps the vendor default (`DEFAULT_CODEX_EFFORT`).
    #[must_use]
    pub fn with_exec_effort(mut self, effort: Option<String>) -> Self {
        self.exec_effort = effort;
        self
    }

    /// Set the per-issue wall-clock budget in minutes.
    #[must_use]
    pub fn with_max_minutes_per_issue(mut self, minutes: u64) -> Self {
        self.budget = self.budget.with_max_minutes_per_issue(minutes);
        self
    }

    /// Set the idle watchdog window in minutes: reap the child after that long
    /// with no output at all. `0` disables it. Unlike the per-issue cap, this
    /// keys on progress rather than elapsed time (docs/adr/0038).
    #[must_use]
    pub fn with_idle_minutes(mut self, minutes: u64) -> Self {
        self.budget = self.budget.with_idle_minutes(minutes);
        self
    }

    /// Set the run's global wall-clock deadline (from `--deadline-hours`). Each
    /// issue's budget is then clamped to it, so an issue started just under the
    /// global limit can't overrun by a whole per-issue window (mirrors
    /// `ClaudeAgent::with_run_deadline`).
    #[must_use]
    pub fn with_run_deadline(mut self, run_deadline: Option<Instant>) -> Self {
        self.budget = self.budget.with_run_deadline(run_deadline);
        self
    }

    /// The single model decision point, in precedence order: the explicit
    /// `--exec-model` override, then the `model` from the user's Codex config, then
    /// `routed` — the role's row in the family table (planning → Sol; execution →
    /// the plan tier via `tier_to_model_effort`). Honouring the config keeps a
    /// subscription account on the model it is entitled to with no explicit flag;
    /// the routed fallback replaces the dead `gpt-5-codex` floor (ADR-0004,
    /// Amendment 2026-07-10).
    /// One `codex exec` command, with the status watcher its hooks write to
    /// started; the caller stops the watcher when the call ends.
    fn watched_command(
        &self,
        model: &str,
        effort: &str,
        root: &Path,
        out_path: &Path,
    ) -> Result<(std::process::Command, status::Watcher)> {
        // Each status hook runs this ralphy program (ADR-0085 D2).
        let exe = ralphy_proc_util::exe::running_exe()?;
        let status = status::Watcher::start(&self.run_dir)?;
        let hooks = StatusHooks {
            exe: &exe,
            file: status.path(),
        };
        Ok((
            build_codex_command(model, effort, root, out_path, hooks),
            status,
        ))
    }

    fn resolve_model(&self, routed: &str) -> String {
        if let Some(m) = self.model.as_deref() {
            return m.to_owned();
        }
        codex_config_model().unwrap_or_else(|| routed.to_owned())
    }

    /// Planning-phase effort for argv/emit: operator flag, else vendor default.
    fn resolved_plan_effort(&self) -> &str {
        self.plan_effort.as_deref().unwrap_or(DEFAULT_CODEX_EFFORT)
    }

    /// Execution-phase effort for argv/emit: the operator's `--exec-effort` flag
    /// wins on every issue; when unset it falls back to `tier_default` — the
    /// effort the plan's complexity rung routed to (ADR-0004, Amendment
    /// 2026-07-24), not a flat `medium`.
    fn resolved_exec_effort<'a>(&'a self, tier_default: &'a str) -> &'a str {
        self.exec_effort.as_deref().unwrap_or(tier_default)
    }
}

/// The rollout files under the sessions dir, none when it is unknown.
fn rollout_files(sessions_dir: Option<&Path>) -> Vec<PathBuf> {
    sessions_dir.map_or_default(|d| list_session_files(d, "jsonl", true, Some("rollout-")))
}

impl Agent for CodexAgent {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn plan(&self, issue: &Issue, ws: &Workspace) -> Result<Plan> {
        let plan_path = ws.plan_path();
        // Planning routes to the flagship model — the highest-leverage step of
        // the run (ADR-0004, Amendment 2026-07-10; the `opus`-planning analogue).
        let model = self.resolve_model(CODEX_MODEL_SOL);
        let out_path = ws.ralphy_dir().join("codex-last.txt");
        let log_path = self.run_dir.join("codex.log");
        // Snapshotting the rollout tree around the call is Codex-specific (ADR-0008
        // D10, appeared-over-grew): a file that APPEARED is this run's session, one
        // that merely grew is a concurrent pre-existing session and is excluded.
        let sessions_dir = codex_sessions_dir();
        let snapshot = || rollout_files(sessions_dir.as_deref());

        let run = || {
            materialize_codex_skills(ws)?;
            install_forge_rules(ws.repo_root())?;
            remove_stale_file(&out_path);
            let before = snapshot();
            let effort = self.resolved_plan_effort();
            let (cmd, status) = self.watched_command(&model, effort, ws.repo_root(), &out_path)?;
            ralphy_core::emit::planning("codex exec", &model, effort, "");
            // Clock the budget at the spawn, not method entry, so the run_deadline
            // clamp isn't eroded by the preceding dir/snapshot setup.
            let timeout = self.budget.timeout(ralphy_core::UNBOUNDED_ISSUE_HORIZON);
            let r = self.run_codex(cmd, ralphy_adapter_support::PLAN_CHARTER, timeout);
            status.stop();
            let r = r?;
            let after = snapshot();
            Ok((r, (before, after)))
        };

        let ralphy_dir = ws.ralphy_dir();
        let charter_path = ws.plan_charter_path();
        let session = run_plan_session(
            PlanCfg {
                issue_number: issue.number,
                ralphy_dir: &ralphy_dir,
                run_dir: &self.run_dir,
                plan_path: &plan_path,
                plan_charter_path: &charter_path,
                charter_body: PROMPT_PLAN_CODEX,
                log_path: &log_path,
                auth_msg: CODEX_AUTH_ERROR_MSG,
                no_plan_msg: "codex produced no plan",
            },
            run,
            is_codex_auth_error,
            // A usage limit during planning is not a generic failure: surface it as
            // a typed `PlanLimit` (with the parsed reset hint) so the runner routes
            // it through the same stop-and-report / auto-resume path as an
            // execute-time `Outcome::Limit`, rather than aborting the whole run.
            |log| {
                ralphy_adapter_support::detect_limit(log, is_codex_limit_text, codex_reset)
                    .map(|reset| PlanLimit { reset }.into())
            },
        )?;

        // None = resumed (finalized plan kept, no vendor run): no rollout payload to
        // fold, so report zero planning tokens — the whole point of the resume fix.
        let (usage, session_id) = match session {
            Some((_, (before, after))) => (
                fold_plan_rollout_usage(&before, &after, &model),
                rollout_session_id(&before, &after),
            ),
            None => (ralphy_core::Usage::default(), None),
        };
        let md = fs::read_to_string(&plan_path).context("reading the written plan.md")?;
        Ok(Plan {
            open_steps: plan::count_open_steps(&md),
            recommended_model: recommended_tier(&md),
            path: plan_path,
            usage,
            session_id,
        })
    }

    fn execute(&self, plan: &Plan, ws: &Workspace) -> Result<Execution> {
        // Execution routes the plan's neutral complexity tier to one rung on the
        // (model, effort) ladder — low→Luna:low, medium→Terra:medium,
        // high→Sol:medium, xhigh→Sol:high (ADR-0004 Amendment 2026-07-24). The
        // tier's effort is the DEFAULT; an explicit `--exec-effort` still wins.
        let (routed_model, routed_effort) = tier_to_model_effort(plan.recommended_model.as_deref());
        let model = self.resolve_model(routed_model);
        let effort = self.resolved_exec_effort(routed_effort);
        let out_path = ws.ralphy_dir().join("codex-last.txt");
        let log_path = self.run_dir.join("codex.log");
        // HEAD before/after bounds the work this call committed (progress guard).
        let before_sha = git::head_sha(ws.repo_root()).unwrap_or_default();
        // Snapshot the rollout tree around the call for appeared-over-grew token
        // capture (ADR-0008 D10), the same rule the Claude adapter uses.
        let sessions_dir = codex_sessions_dir();
        let snapshot = || rollout_files(sessions_dir.as_deref());

        let run = || {
            materialize_codex_skills(ws)?;
            install_forge_rules(ws.repo_root())?;
            remove_stale_file(&out_path);
            let before = snapshot();
            let (cmd, status) = self.watched_command(&model, effort, ws.repo_root(), &out_path)?;
            ralphy_core::emit::executing("codex exec", 0, &model, effort, "");
            // Clock the budget at the spawn, not method entry, so the run_deadline
            // clamp isn't eroded by the preceding dir/snapshot setup.
            let timeout = self.budget.timeout(ralphy_core::UNBOUNDED_ISSUE_HORIZON);
            let r = self.run_codex(cmd, &execute_charter(), timeout);
            status.stop();
            let r = r?;
            let after = snapshot();
            Ok((r, (before, after)))
        };

        let ralphy_dir = ws.ralphy_dir();
        let (r, (before, after)) = run_exec_session(
            ExecCfg {
                ralphy_dir: &ralphy_dir,
                run_dir: &self.run_dir,
                log_path: &log_path,
                auth_msg: CODEX_AUTH_ERROR_MSG,
            },
            run,
            is_codex_auth_error,
        )?;

        let after_sha = git::head_sha(ws.repo_root()).unwrap_or_default();
        let committed = before_sha != after_sha;
        let out = fs::read_to_string(&out_path).unwrap_or_default();

        let outcome =
            classify_codex_outcome(r.exited_cleanly, r.timed_out, committed, &out, &r.log);
        info!(
            ?outcome,
            exited_cleanly = r.exited_cleanly,
            timed_out = r.timed_out,
            committed,
            "codex execution ended"
        );
        Ok(Execution {
            outcome,
            usage: fold_execute_rollout_usage(&before, &after, &model),
            session_id: rollout_session_id(&before, &after),
        })
    }
}

#[cfg(test)]
mod tests;
