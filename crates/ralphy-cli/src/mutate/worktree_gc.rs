//! `ralphy worktree gc`: the collector of finished Agent worktrees, or the
//! removal of one with `--path`; and the `trees` field of `ralphy worktree
//! list --format json`.

use std::path::PathBuf;

use clap::Args;
use ralphy_core::agent_worktrees::{
    self, CollectReport, Discard, KeepReason, Mode, Tree, TreeKind, TreeState,
};

use crate::output::Format;
use crate::runlock;
use crate::runlock::guard_run_lock;

#[derive(Args)]
pub(crate) struct WorktreeGcArgs {
    /// Any folder inside the repo or inside one of its worktrees.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// Show what would be removed and change nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,

    /// Output: text (the default) or `json`.
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: Format,

    /// Remove only the worktree at this path. Refused for a Checkout and while
    /// the run or console that made it works. A worktree no agent made goes
    /// only when it has no changes, unless --discard; its branch stays.
    #[arg(long, value_name = "PATH")]
    pub(crate) path: Option<PathBuf>,

    /// With --path: remove the worktree even when its changes, or commits no
    /// branch holds, are lost. A branch with commits of its own stays.
    #[arg(long, requires = "path")]
    pub(crate) discard: bool,
}

/// `ralphy worktree gc [--path <p> [--discard]] [--dry-run] [--format json]`.
/// A run that changes the repo takes the run lock of the primary, as `add`
/// and `remove` do; a dry run only reads.
pub(super) fn worktree_gc(args: &WorktreeGcArgs) -> anyhow::Result<()> {
    let start = ralphy_core::git::resolve_toplevel(&args.repo)?;
    let mode = if args.dry_run {
        Mode::DryRun
    } else {
        let primary = ralphy_core::checkouts::primary(&start)?;
        let ws = ralphy_core::Workspace::new(&primary);
        guard_run_lock(&ws, "worktree gc", runlock::pid_is_alive)?;
        Mode::Apply
    };
    let report = match &args.path {
        Some(path) => agent_worktrees::remove_one(&start, path, discard(args), mode)?,
        None => agent_worktrees::collect(&start, mode)?,
    };
    if args.format == Format::Json {
        outln!("{}", serde_json::to_string(&report)?);
    } else {
        print_report(&report);
    }
    Ok(())
}

fn discard(args: &WorktreeGcArgs) -> Discard {
    if args.discard {
        Discard::Yes
    } else {
        Discard::No
    }
}

fn print_report(report: &CollectReport) {
    for path in &report.removed {
        outln!("removed {path}");
    }
    for path in &report.pruned {
        outln!("pruned {path}");
    }
    for kept in &report.kept {
        outln!("kept {}: {}", kept.path, reason_text(kept.reason));
    }
    for refused in &report.refused {
        outln!("refused {}: {}", refused.path, refused.error);
    }
    for branch in &report.branches_kept {
        outln!("branch kept: {} ({})", branch.branch, branch.why);
    }
}

/// The kebab-case word the JSON output uses for a reason.
fn reason_text(reason: KeepReason) -> String {
    match reason {
        KeepReason::PendingChanges => "pending-changes",
        KeepReason::UniqueCommits => "unique-commits",
        KeepReason::LockedLive => "locked-live",
        KeepReason::OriginLive => "origin-live",
        KeepReason::Checkout => "checkout",
        KeepReason::Operator => "operator",
    }
    .to_owned()
}

/// One line of `worktree list` for each tree that is not the primary or a
/// Checkout: its path, its branch, who made it and its state.
pub(super) fn other_trees(start: &std::path::Path) -> anyhow::Result<Vec<String>> {
    let trees = agent_worktrees::inventory(start)?;
    Ok(trees.iter().filter_map(tree_line).collect())
}

fn tree_line(tree: &Tree) -> Option<String> {
    let maker = match tree.kind {
        TreeKind::Primary | TreeKind::Checkout => return None,
        TreeKind::AgentWorktree => "made by an agent",
        TreeKind::Operator => "not made by an agent",
    };
    let branch = match tree.branch.as_str() {
        "" => "(no branch)",
        branch => branch,
    };
    let place = if tree.outside_root {
        ", outside the project"
    } else {
        ""
    };
    let state = state_text(tree.state);
    Some(format!("{}  {branch}  ({maker}{state}{place})", tree.path))
}

fn state_text(state: TreeState) -> &'static str {
    match state {
        TreeState::Finished => ", finished",
        TreeState::PendingChanges => ", uncommitted changes",
        TreeState::UniqueCommits => ", commits that are not merged",
        TreeState::LockedLive | TreeState::OriginLive => ", in use",
        TreeState::NotAgent => "",
    }
}

/// The JSON of `worktree list`: the old `primary` and `worktrees` fields as
/// they were, plus `trees`, every working tree git lists. When the inventory
/// fails, the error goes to stderr and `trees` is left out, so the list answers.
pub(super) fn list_json(
    start: &std::path::Path,
    listing: &ralphy_core::checkouts::Listing,
) -> anyhow::Result<String> {
    let mut out = serde_json::Map::new();
    out.insert(
        "primary".to_owned(),
        serde_json::to_value(&listing.primary)?,
    );
    out.insert(
        "worktrees".to_owned(),
        serde_json::to_value(&listing.worktrees)?,
    );
    match agent_worktrees::inventory(start) {
        Ok(trees) => out.insert("trees".to_owned(), serde_json::to_value(trees)?),
        Err(error) => {
            eoutln!("warning: listing every working tree failed: {error:#}");
            None
        }
    };
    Ok(serde_json::Value::Object(out).to_string())
}
