//! The agent adapters of a run: one constructor per vendor, and the choice
//! between one agent and a split pair (ADR-0009).

use std::path::PathBuf;
use std::time::Instant;

use ralphy_agent_claude::ClaudeAgent;
use ralphy_agent_codex::CodexAgent;
use ralphy_agent_copilot::CopilotAgent;
use ralphy_agent_cursor::CursorAgent;
use ralphy_agent_kimi::KimiAgent;
use ralphy_agent_opencode::OpenCodeAgent;
use ralphy_core::Agent;

use super::{
    antigravity, effort_strings, ResolvedAntigravity, ResolvedClaude, ResolvedCopilot,
    ResolvedCursor, ResolvedEffort,
};
use crate::cli::{CliAgent, RunArgs};
use crate::{config, non_empty, split_agent};

/// The agent of a run. When `planner` equals `executor` the core gets that one
/// adapter unwrapped; otherwise a `SplitAgent` sends each phase to its own.
pub(crate) fn run_agent(
    planner: CliAgent,
    executor: CliAgent,
    build: impl Fn(CliAgent) -> Box<dyn Agent>,
) -> Box<dyn Agent> {
    let built = build(executor);
    if planner == executor {
        return built;
    }
    Box::new(split_agent::SplitAgent {
        planner: build(planner),
        executor: built,
    })
}

/// Build the adapter of one `CliAgent` with the resolved settings of the run.
#[expect(
    clippy::too_many_arguments,
    reason = "it takes the resolved settings of each vendor adapter"
)]
pub(crate) fn build_agent(
    which: CliAgent,
    args: &RunArgs,
    run_dir: PathBuf,
    run_deadline: Option<Instant>,
    persisted_opencode_model: Option<String>,
    claude: &ResolvedClaude,
    effort: ResolvedEffort,
    copilot: &ResolvedCopilot,
    cursor: &ResolvedCursor,
    antigravity: &ResolvedAntigravity,
    idle_minutes: Option<u64>,
) -> Box<dyn Agent> {
    let budget = Budget {
        run_deadline,
        max_minutes_per_issue: claude.max_minutes_per_issue,
        // The headless adapters drive one child shape, so they get a resolved idle
        // window; Claude picks per execution path (its interactive session has a
        // coarser progress signal) and so keeps the `Option`.
        idle_minutes: idle_minutes.unwrap_or(ralphy_core::DEFAULT_IDLE_MINUTES),
    };
    match which {
        CliAgent::Claude => Box::new(
            claude_agent(args, claude, effort, run_dir)
                .with_run_deadline(run_deadline)
                .with_idle_minutes(idle_minutes),
        ),
        CliAgent::Codex => Box::new(codex_agent(args, effort, run_dir, &budget)),
        CliAgent::Copilot => Box::new(copilot_agent(copilot, effort, run_dir, &budget)),
        CliAgent::Cursor => Box::new(cursor_agent(cursor, run_dir, &budget)),
        CliAgent::Kimi => Box::new(kimi_agent(args, effort, run_dir, &budget)),
        CliAgent::OpenCode => Box::new(opencode_agent(
            args,
            persisted_opencode_model,
            effort,
            run_dir,
            &budget,
        )),
        CliAgent::Antigravity => antigravity::boxed(
            antigravity,
            claude,
            run_dir,
            run_deadline,
            budget.idle_minutes,
        ),
    }
}

/// The time limits every headless adapter gets.
struct Budget {
    run_deadline: Option<Instant>,
    max_minutes_per_issue: u64,
    idle_minutes: u64,
}

fn claude_agent(
    args: &RunArgs,
    claude: &ResolvedClaude,
    effort: ResolvedEffort,
    run_dir: PathBuf,
) -> ClaudeAgent {
    let (plan_effort, exec_effort) = effort_strings(effort);
    ClaudeAgent::new(non_empty(claude.plan_model.clone()), plan_effort, run_dir)
        .with_exec_config(
            exec_model_flag(args),
            exec_effort,
            claude.default_exec_model.clone(),
            claude.max_minutes_per_issue,
            claude.remote_control,
            args.headless_exec,
            args.max_exec_calls,
        )
        .with_guard_proof_waiver(claude.run_without_guard_proof)
}

fn codex_agent(
    args: &RunArgs,
    effort: ResolvedEffort,
    run_dir: PathBuf,
    budget: &Budget,
) -> CodexAgent {
    let (plan_effort, exec_effort) = effort_strings(effort);
    CodexAgent::new(exec_model_flag(args), run_dir)
        .with_plan_effort(plan_effort)
        .with_exec_effort(exec_effort)
        .with_run_deadline(budget.run_deadline)
        .with_max_minutes_per_issue(budget.max_minutes_per_issue)
        .with_idle_minutes(budget.idle_minutes)
}

fn copilot_agent(
    copilot: &ResolvedCopilot,
    effort: ResolvedEffort,
    run_dir: PathBuf,
    budget: &Budget,
) -> CopilotAgent {
    let (plan_effort, exec_effort) = effort_strings(effort);
    CopilotAgent::new(copilot.exec_model.clone(), run_dir)
        .with_plan_model(copilot.plan_model.clone())
        .with_plan_effort(plan_effort.or_else(|| copilot.plan_effort.clone()))
        .with_exec_effort(exec_effort.or_else(|| copilot.exec_effort.clone()))
        .with_allow_builtin_mcps(copilot.allow_builtin_mcps)
        .with_run_deadline(budget.run_deadline)
        .with_max_minutes_per_issue(budget.max_minutes_per_issue)
        .with_idle_minutes(budget.idle_minutes)
}

fn cursor_agent(cursor: &ResolvedCursor, run_dir: PathBuf, budget: &Budget) -> CursorAgent {
    CursorAgent::new(cursor.exec_model.clone(), run_dir)
        .with_plan_model(cursor.plan_model.clone())
        .with_allow_indexing(cursor.allow_indexing)
        .with_run_deadline(budget.run_deadline)
        .with_max_minutes_per_issue(budget.max_minutes_per_issue)
        .with_idle_minutes(budget.idle_minutes)
}

fn kimi_agent(
    args: &RunArgs,
    effort: ResolvedEffort,
    run_dir: PathBuf,
    budget: &Budget,
) -> KimiAgent {
    let (plan_effort, exec_effort) = effort_strings(effort);
    KimiAgent::new(exec_model_flag(args), run_dir)
        .with_plan_effort(plan_effort)
        .with_exec_effort(exec_effort)
        .with_run_deadline(budget.run_deadline)
        .with_max_minutes_per_issue(budget.max_minutes_per_issue)
        .with_idle_minutes(budget.idle_minutes)
}

fn opencode_agent(
    args: &RunArgs,
    persisted_model: Option<String>,
    effort: ResolvedEffort,
    run_dir: PathBuf,
    budget: &Budget,
) -> OpenCodeAgent {
    let (plan_effort, exec_effort) = effort_strings(effort);
    let model = config::resolve_opencode_model(args.exec_model.clone(), persisted_model);
    OpenCodeAgent::new(model, run_dir)
        .with_variant(non_empty(args.exec_variant.clone().unwrap_or_default()))
        .with_plan_effort(plan_effort)
        .with_exec_effort(exec_effort)
        .with_run_deadline(budget.run_deadline)
        .with_max_minutes_per_issue(budget.max_minutes_per_issue)
        .with_idle_minutes(budget.idle_minutes)
}

/// `--exec-model`, where an empty value is no value.
fn exec_model_flag(args: &RunArgs) -> Option<String> {
    non_empty(args.exec_model.clone().unwrap_or_default())
}

#[cfg(test)]
mod tests;
