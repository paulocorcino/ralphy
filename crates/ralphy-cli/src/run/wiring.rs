//! Run-config wiring: the vendor-neutral plumbing `run_cmd` uses to turn resolved
//! flags into a ready-to-drive run — queue construction, adapter selection, agent
//! preflight, per-phase limit stance, the env scrub, the operating-branch derivation,
//! and the tracing/presenter install. All pure of the final-panel reporting (that
//! lives in [`super::report`]); none of it owns lifecycle ordering — the orchestrator
//! keeps the ordering-sensitive side effects in `run_cmd`.

use anyhow::Result;
use ralphy_core::{github, BranchMode};
use tracing::warn;

mod agents;
mod antigravity;
mod effort;
mod logging;

pub(crate) use agents::{build_agent, run_agent};
pub(crate) use antigravity::{resolve_antigravity, ResolvedAntigravity};
pub(crate) use effort::RunEffort;
pub(crate) use logging::{init_tracing, ConsoleOpts};

use crate::cli::{CliAgent, RunArgs};
use crate::{config, events, telegram};

/// The Claude-only run knobs resolved once (flag > settings.json >
/// hardcoded default, ADR-0010) so the executor and an optional split planner
/// share one value. Strings are guaranteed non-empty by the resolvers.
pub(crate) struct ResolvedClaude {
    pub(crate) plan_model: String,
    pub(crate) default_exec_model: String,
    pub(crate) max_minutes_per_issue: u64,
    pub(crate) remote_control: bool,
    /// `claude.run_without_guard_proof_i_understand_the_risk`, persisted-only:
    /// a per-run flag would make a session without the hook proof a
    /// one-keystroke decision.
    pub(crate) run_without_guard_proof: bool,
}

/// The two Copilot per-phase model overrides resolved once (flag, then
/// settings.json, then `None`, ADR-0010/ADR-0041 D4) so the executor and an
/// optional split planner share one value. `None` on either field omits
/// `--model` for that phase.
pub(crate) struct ResolvedCopilot {
    pub(crate) plan_model: Option<String>,
    pub(crate) exec_model: Option<String>,
    /// The per-phase reasoning-effort REQUESTS, in the order of
    /// [`config::resolve_effort`]. The adapter clamps whatever arrives per
    /// model (ADR-0041 D5a).
    pub(crate) plan_effort: Option<String>,
    pub(crate) exec_effort: Option<String>,
    /// D7's escape hatch (ADR-0041), persisted-only — a per-run flag would make
    /// giving Copilot back its credentialled MCP server a one-keystroke decision.
    pub(crate) allow_builtin_mcps: bool,
}

/// Resolve the Copilot model and effort of each phase (ADR-0041 D4). Each model
/// resolves independently through [`config::resolve_optional_model`]: the
/// phase's own flag, then the persisted `copilot.plan_model`/`copilot.exec_model`,
/// then `None` (omit `--model`, the account's own default).
pub(crate) fn resolve_copilot(
    plan_flag: Option<String>,
    exec_flag: Option<String>,
    effort: RunEffort,
    persisted: &ralphy_agent_copilot::CopilotSettings,
) -> ResolvedCopilot {
    let (plan_effort, exec_effort) = effort.for_agent(
        persisted.plan_effort.as_deref(),
        persisted.exec_effort.as_deref(),
    );
    ResolvedCopilot {
        plan_model: config::resolve_optional_model(plan_flag, persisted.plan_model.clone()),
        exec_model: config::resolve_optional_model(exec_flag, persisted.exec_model.clone()),
        plan_effort,
        exec_effort,
        allow_builtin_mcps: persisted.allow_builtin_mcp_servers_i_understand_the_risk,
    }
}

/// The Cursor per-phase model overrides and the D6 escape hatch, resolved once
/// (flag, then settings.json, then `None`) so the executor and an optional split
/// planner share one value.
///
/// `None` on either model does NOT omit `--model` — the adapter sends `auto`,
/// because on this vendor an absent flag means "whatever the last invocation left
/// behind" (ADR-0042 D4).
pub(crate) struct ResolvedCursor {
    pub(crate) plan_model: Option<String>,
    pub(crate) exec_model: Option<String>,
    /// D6's escape hatch, persisted-only: a per-run flag would make uploading the
    /// operator's repository to a vendor a one-keystroke decision.
    pub(crate) allow_indexing: bool,
}

/// Resolve the Cursor per-phase model overrides and the indexing opt-in
/// (ADR-0042 D4/D6), mirroring [`resolve_copilot`].
pub(crate) fn resolve_cursor(
    plan_flag: Option<String>,
    exec_flag: Option<String>,
    persisted: &ralphy_agent_cursor::CursorSettings,
) -> ResolvedCursor {
    ResolvedCursor {
        plan_model: config::resolve_optional_model(plan_flag, None),
        exec_model: config::resolve_optional_model(exec_flag, None),
        allow_indexing: persisted.allow_codebase_indexing_i_understand_the_risk,
    }
}

/// Build the run's issue queue and the explicitly-named ("forced") issue set. Two
/// paths:
///   `--issues`: an explicit, ordered selection — fetch each number directly
///     (label-agnostic, no dependency re-ordering) and run the list AS GIVEN, so
///     the run drains it as a sequence. This bypasses the label question entirely.
///   default: the label-built queue, optionally narrowed by `--only-issue`, then
///     ordered by dependency.
/// The forced set is `--issues 5,3,9` verbatim, or the single `--only-issue N`
/// folded into a one-element list, or empty for the ordinary label queue — handed
/// to the core so `stop-before` is ignored on exactly these issues (parity with the
/// ps1 `$OnlyIssue` guard, generalized to a set). No lifecycle side effects
/// (env/threads), so it lives outside the orchestrator's ordering.
pub(crate) fn build_run_queue(
    args: &RunArgs,
    assignee: Option<&str>,
    effective_labels: &[String],
    repo_root: &std::path::Path,
) -> Result<(Vec<ralphy_core::Issue>, Vec<u64>)> {
    let forced_issues = forced_issue_set(args);
    let queue = if args.issues.is_empty() {
        label_queue(args.only_issue, assignee, effective_labels, repo_root)?
    } else {
        fetch_selected(&args.issues, repo_root)?
    };
    Ok((queue, forced_issues))
}

/// The issues whose `stop-before` is ignored: `--issues` verbatim, else the
/// single `--only-issue`, else none.
fn forced_issue_set(args: &RunArgs) -> Vec<u64> {
    if args.issues.is_empty() {
        args.only_issue.into_iter().collect()
    } else {
        args.issues.clone()
    }
}

/// The issues of `--issues`, in the order given.
fn fetch_selected(numbers: &[u64], repo_root: &std::path::Path) -> Result<Vec<ralphy_core::Issue>> {
    let mut selected = Vec::with_capacity(numbers.len());
    for number in numbers {
        selected.push(github::fetch_issue(*number, repo_root)?);
    }
    Ok(selected)
}

/// The open issues that carry the queue labels, ordered by dependency.
fn label_queue(
    only_issue: Option<u64>,
    assignee: Option<&str>,
    effective_labels: &[String],
    repo_root: &std::path::Path,
) -> Result<Vec<ralphy_core::Issue>> {
    // `--only-issue` fetches its single target unfiltered (criterion 5), so drop
    // the assignee filter on that path; a bare label queue applies it.
    let queue_assignee = if only_issue.is_some() { None } else { assignee };
    let mut queue = github::list_queue(effective_labels, queue_assignee, repo_root)?;
    if let Some(only) = only_issue {
        queue.retain(|i| i.number == only);
    }
    Ok(order_by_dependency(queue, repo_root))
}

/// Order by dependency (Blocked-by edges + split-bundle children), ascending
/// number as tie-break — the pending list shown to the user IS the sequence
/// `run_queue` will work, and a dependency-consistent order lets one run drain
/// a graph whose numbering disagrees with its edges.
///
/// Fetch the full open-issue set so a blocker that sits OUTSIDE the queue but is
/// itself open (a partially-labelled chain) still orders the queue: edges are
/// walked transitively through those out-of-queue nodes. Best-effort — on a `gh`
/// failure fall back to in-queue-only ordering rather than abort the run. Skip
/// the extra call when ordering can't matter (0 or 1 issue).
fn order_by_dependency(
    queue: Vec<ralphy_core::Issue>,
    repo_root: &std::path::Path,
) -> Vec<ralphy_core::Issue> {
    if queue.len() <= 1 {
        return ralphy_core::blocked::sort_queue(queue);
    }
    match github::list_open_issues(repo_root) {
        Ok(open) => ralphy_core::blocked::sort_queue_in_graph(queue, &open),
        Err(e) => {
            warn!(
                error = %e,
                "could not list open issues for dependency ordering; using in-queue edges only"
            );
            ralphy_core::blocked::sort_queue(queue)
        }
    }
}

/// Resolve which adapter plans: the explicit `--plan-agent`, or `--agent` when
/// the flag is omitted. An absent flag MUST equal `--agent` so a single-agent run
/// is unchanged (docs/adr/0009).
pub(crate) fn resolve_plan_agent(plan_agent: Option<CliAgent>, agent: CliAgent) -> CliAgent {
    plan_agent.unwrap_or(agent)
}

/// Remove `RALPHY_EVENTS_TOKEN` and `RALPHY_TELEGRAM_TOKEN` from the process
/// environment so no spawned child (adapter/agent) inherits the sink's bearer
/// token or the bot token (ADR-0019, ADR-0072 D7). Called once at boot after both
/// effective tokens are resolved and captured — the run keeps using them,
/// children never see them. Mirrors the `ANTHROPIC_API_KEY` scrub.
pub(crate) fn strip_secret_tokens_from_env() {
    #[expect(
        clippy::disallowed_methods,
        reason = "both callers run before the first worker thread starts, so no other \
                  thread reads the environment while it changes"
    )]
    std::env::remove_var(events::config::TOKEN_ENV);
    #[expect(
        clippy::disallowed_methods,
        reason = "both callers run before the first worker thread starts, so no other \
                  thread reads the environment while it changes"
    )]
    std::env::remove_var(telegram::config::TOKEN_ENV);
}

/// The operating run branch commits land on, for the `data.git.branch` block
/// (ADR-0019 amendment #96): a fresh `afk/run-<stamp>` in `new` mode (matching the
/// `afk/run-{stamp}` format the runner cuts), or the current branch in `current`
/// mode (empty when the current branch could not be resolved). Resolved before the
/// events ctx so `data.git` is constant from the first event.
pub(crate) fn operating_branch(
    mode: BranchMode,
    stamp: &str,
    start_branch: Option<&str>,
) -> String {
    match mode {
        BranchMode::New => format!("afk/run-{stamp}"),
        BranchMode::Current => start_branch.unwrap_or_default().to_owned(),
    }
}

/// Pure predicate layer: returns `Err(message)` for the first agent the `locate`
/// closure reports absent, else `Ok(())`. The `locate` indirection lets unit
/// tests inject a fake resolver with no PATH dependency.
///
/// The closure takes the AGENT, not its `cli_name()`: for Cursor the selector and
/// the binary are different names (`cursor` vs `cursor-agent`/`agent`, ADR-0042
/// D14), so a name-keyed resolver looks for a binary that does not exist and
/// aborts every Cursor run at the preflight. The message still names the
/// selector, which is what the operator typed.
pub(crate) fn check_agents_present(
    executor: CliAgent,
    planner: CliAgent,
    locate: impl Fn(CliAgent) -> bool,
) -> Result<(), String> {
    for which in [executor, planner] {
        let cli = which.cli_name();
        if !locate(which) {
            return Err(format!(
                "the `{cli}` CLI was not found on PATH, PATHEXT, or ~/.local/bin. \
                Install it, or select another agent with --agent / --plan-agent."
            ));
        }
    }
    Ok(())
}

/// Thin wrapper that wires `check_agents_present` to the real resolvers and maps
/// the string error into `anyhow`. Each vendor is probed through the SAME locator
/// its adapter spawns through, so detection and execution can never disagree.
pub(crate) fn preflight_agents(executor: CliAgent, planner: CliAgent) -> Result<()> {
    check_agents_present(executor, planner, |a| match a {
        CliAgent::Cursor => ralphy_agent_cursor::locate_cursor().is_some(),
        CliAgent::Antigravity => ralphy_proc_util::antigravity::locate_agy().is_some(),
        CliAgent::OpenCode => ralphy_proc_util::opencode::locate_opencode().is_some(),
        CliAgent::Claude | CliAgent::Codex | CliAgent::Copilot | CliAgent::Kimi => {
            ralphy_adapter_support::locate_program(a.cli_name()).is_some()
        }
    })
    .map_err(|e| anyhow::anyhow!(e))?;
    if [executor, planner].contains(&CliAgent::Cursor) {
        let program = ralphy_agent_cursor::locate_cursor();
        ralphy_proc_util::cursor::refuse_grok_build(program.as_deref())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
