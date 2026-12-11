//! The **pure** projection from the runstate fold to the run-snapshot document
//! (ADR-0047 §5): `(SnapshotCtx, RunState) -> RunSnapshot`.
//!
//! No process, no clock, no filesystem — everything time- or environment-derived
//! arrives in [`SnapshotCtx`], minted once at run boot. That is what lets this be
//! unit-tested like the `CloudEvents` envelope mapper and the fold itself; the
//! writing lives in `run::snapshot_engine`.

use ralphy_run_snapshot::{
    AgentBlock, IssueBlock, PhaseBlock, PhaseTokens, PlanBlock, PlanStepBlock, QueueBlock,
    RunSnapshot, SleepBlock,
};

use super::{IssueStatus, RunState, UsageLite};
use crate::plan_progress::PlanProgress;

/// The run facts the fold does not carry: identity, where it runs, and when it
/// started. Constant for the life of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnapshotCtx {
    pub runid: String,
    pub pid: u32,
    /// The repo slug (`owner/name`), matching the events `git.repository`.
    pub repo: String,
    pub branch: String,
    /// RFC 3339, local offset — the same shape the run lock records.
    pub started_at: String,
    /// REPO-RELATIVE, never absolute and never the plan's text: what the browser
    /// hands straight to the confined `file.read` verb (ADR-0047 §5).
    pub plan_path: String,
}

/// Project `state` into the document a reader renders.
///
/// The `issues` array is the WHOLE queue trail in [`RunState::order`] order —
/// folded entries carry their status, queue entries never entered carry
/// `"pending"` — so the panel's trail shows queued issues without the browser
/// merging anything.
///
/// `plan` arrives as an argument rather than out of [`RunState`]: it is polled
/// from the filesystem, and the fold is built from `tracing` events only (#330).
pub(crate) fn project(ctx: &SnapshotCtx, state: &RunState, plan: &PlanProgress) -> RunSnapshot {
    RunSnapshot {
        v: ralphy_run_snapshot::SNAPSHOT_VERSION,
        runid: ctx.runid.clone(),
        pid: ctx.pid,
        title: state.title.clone(),
        repo: ctx.repo.clone(),
        branch: ctx.branch.clone(),
        plan_agent: state.plan_agent.clone(),
        exec_agent: state.exec_agent.clone(),
        started_at: ctx.started_at.clone(),
        plan_path: ctx.plan_path.clone(),
        queue: QueueBlock {
            total: state.total,
            order: state.order.clone(),
            stop_before: state.stop_before,
        },
        issues: trail(state),
        phase: PhaseBlock {
            active: state.active,
            state: state.run_phase().to_owned(),
            // Always `None` here, and that is the module's purity holding: the
            // phase clock's anchor is a wall-clock instant, and this function has
            // no clock. `run::snapshot_engine` stamps it, because only something
            // comparing consecutive projections can tell a phase CHANGE from a
            // phase, and only a changed phase may restamp the anchor.
            since: None,
            sleep: state.sleep.as_ref().map(|s| SleepBlock {
                reset: (!s.reset.is_empty()).then(|| s.reset.clone()),
                target_epoch: s.target_epoch,
            }),
            final_summary: state.final_summary.clone(),
            agent: state.agent.as_ref().map(|a| AgentBlock {
                state: a.state.clone(),
                since: a.since.clone(),
                detail: a.detail.clone(),
            }),
        },
        plan: plan_block(plan, state),
        tokens: phase_tokens(state),
    }
}

/// The usage of each finished phase the fold holds, per issue in fold order.
fn phase_tokens(state: &RunState) -> Vec<PhaseTokens> {
    let phase = |issue: u64, name: &str, usage: &UsageLite| PhaseTokens {
        issue: Some(issue),
        phase: name.to_owned(),
        input: usage.input,
        output: usage.output,
        cache_read: usage.cache_read,
        cache_write: usage.cache_creation,
    };
    let mut out = Vec::new();
    for e in &state.issues {
        out.extend(e.plan_usage.as_ref().map(|u| phase(e.number, "plan", u)));
        out.extend(e.exec_usage.as_ref().map(|u| phase(e.number, "execute", u)));
    }
    out
}

/// The plan block, keyed to the active issue: a plan armed for a DIFFERENT issue
/// (the previous one's, still on disk between issues) projects as absent. The
/// engine arms off the plan EVENT's own issue number, so this check is an
/// independent second opinion — when the two disagree the document carries no
/// plan at all, never the wrong issue's (#330).
fn plan_block(plan: &PlanProgress, state: &RunState) -> PlanBlock {
    if plan.issue.is_none() || plan.issue != state.active {
        return PlanBlock::default();
    }
    PlanBlock {
        issue: plan.issue,
        steps: plan
            .steps
            .iter()
            .map(|s| PlanStepBlock {
                text: s.text.clone(),
                status: s.status.wire().to_owned(),
            })
            .collect(),
    }
}

/// The merged issue trail: the working order first (falling back to the light
/// queue scope when `queue.built` carried no order), then any folded issue
/// neither names — a forced `--only-issue` run has issues outside the order.
fn trail(state: &RunState) -> Vec<IssueBlock> {
    let mut numbers: Vec<u64> = if state.order.is_empty() {
        state.queue.iter().map(|q| q.number).collect()
    } else {
        state.order.clone()
    };
    for entry in &state.issues {
        if !numbers.contains(&entry.number) {
            numbers.push(entry.number);
        }
    }
    numbers.into_iter().map(|n| block(state, n)).collect()
}

fn block(state: &RunState, number: u64) -> IssueBlock {
    let queue_title = state
        .queue
        .iter()
        .find(|q| q.number == number)
        .map(|q| q.title.clone());
    match state.issues.iter().find(|e| e.number == number) {
        Some(e) => IssueBlock {
            number,
            // The fold seeds an entry with an empty title when the issue was
            // materialized by a numberless adapter event; the queue scope knows it.
            title: if e.title.is_empty() {
                queue_title.unwrap_or_default()
            } else {
                e.title.clone()
            },
            status: status_wire(e.status).to_owned(),
            kind: e.kind.map(|k| k.skip_wire().to_owned()),
            blocked_by: e.blocked_by.clone(),
            model: e.model.clone(),
            effort: e.effort.clone(),
            budget_min: e.budget_min,
            idle_reaped: e.idle_reaped,
        },
        None => IssueBlock {
            number,
            title: queue_title.unwrap_or_default(),
            status: "pending".to_owned(),
            ..IssueBlock::default()
        },
    }
}

/// The terminal statuses use `status_wire` so the snapshot and the
/// `run.finished.issues` rollup cannot drift (ADR-0047 §5); the two non-terminal
/// ones get the phase vocabulary the panel already renders.
pub(crate) fn status_wire(status: IssueStatus) -> &'static str {
    status.status_wire().unwrap_or(match status {
        IssueStatus::Executing => "executing",
        IssueStatus::Planning
        | IssueStatus::Planned
        | IssueStatus::Done
        | IssueStatus::Skipped
        | IssueStatus::Blocked
        | IssueStatus::Infeasible
        | IssueStatus::NeedsSplit
        | IssueStatus::NonGreen
        | IssueStatus::Hitl => "planning",
    })
}
#[cfg(test)]
mod tests;
