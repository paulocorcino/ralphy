//! The collector (ADR-0100 D9, D9a): it removes each finished Agent worktree
//! through the one safe removal by path (D11), prunes a finished one whose
//! folder is gone, and reports every other tree as kept, with its reason.

use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;

use super::{inventory, paths, primary_of, record, Tree, TreeKind, TreeState};
use crate::checkouts::{entries, remove_tree, RemoveError};
use crate::git::git;

/// Whether [`collect`] changes the repo or only reports what it would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Apply,
    /// Compute the same report and run no command that changes the repo.
    DryRun,
}

/// Why the collector keeps a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeepReason {
    PendingChanges,
    UniqueCommits,
    LockedLive,
    OriginLive,
    Checkout,
    Operator,
}

/// A tree the collector keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Kept {
    pub path: String,
    pub reason: KeepReason,
}

/// A finished tree whose removal git or a gate refused: it is still there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refused {
    pub path: String,
    pub error: String,
}

/// A branch `branch -d` refused after its tree was removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptBranch {
    pub branch: String,
    pub why: String,
}

/// What one pass of the collector did, or would do in [`Mode::DryRun`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CollectReport {
    /// The trees removed, in git's spelling.
    pub removed: Vec<String>,
    /// The trees whose folder was gone and whose entry git pruned.
    pub pruned: Vec<String>,
    pub kept: Vec<Kept>,
    pub refused: Vec<Refused>,
    pub branches_kept: Vec<KeptBranch>,
}

/// What the collector does with one tree.
pub(super) enum Step {
    Remove,
    Prune,
    Keep(KeepReason),
}

/// Collect the finished Agent worktrees of the repo containing `start`.
pub fn collect(start: &Path, mode: Mode) -> Result<CollectReport> {
    let entries = entries(start)?;
    let primary = Path::new(primary_of(&entries)?).to_path_buf();
    let mut report = CollectReport::default();
    let mut finished = Vec::new();
    for tree in inventory(start)?
        .into_iter()
        .filter(|t| t.kind != TreeKind::Primary)
    {
        match step(&tree) {
            Step::Keep(reason) => report.kept.push(Kept {
                path: tree.path,
                reason,
            }),
            Step::Prune => report.pruned.push(tree.path),
            Step::Remove => finished.push(tree),
        }
    }
    if mode == Mode::DryRun {
        report.removed = finished.into_iter().map(|t| t.path).collect();
        return Ok(report);
    }
    if !report.pruned.is_empty() {
        git(&primary, &["worktree", "prune"]).context("pruning the trees whose folder is gone")?;
    }
    for tree in finished {
        let locked = entries.iter().any(|e| e.path == tree.path && e.locked);
        remove_finished(&primary, &tree, locked, &mut report);
    }
    forget_removed(start)?;
    Ok(report)
}

pub(super) fn step(tree: &Tree) -> Step {
    match tree.kind {
        TreeKind::Primary | TreeKind::Operator => Step::Keep(KeepReason::Operator),
        TreeKind::Checkout => Step::Keep(KeepReason::Checkout),
        TreeKind::AgentWorktree => match keep_reason(tree.state) {
            Some(reason) => Step::Keep(reason),
            None if Path::new(&tree.path).is_dir() => Step::Remove,
            None => Step::Prune,
        },
    }
}

/// Why an Agent worktree in `state` is kept; `None` when it is finished.
fn keep_reason(state: TreeState) -> Option<KeepReason> {
    match state {
        TreeState::Finished => None,
        TreeState::PendingChanges => Some(KeepReason::PendingChanges),
        TreeState::UniqueCommits => Some(KeepReason::UniqueCommits),
        TreeState::LockedLive => Some(KeepReason::LockedLive),
        TreeState::OriginLive => Some(KeepReason::OriginLive),
        TreeState::NotAgent => Some(KeepReason::Operator),
    }
}

/// Remove one finished tree, and its branch when an agent created it. A
/// finished tree that is locked has a lock whose process is dead (D9a).
pub(super) fn remove_finished(
    primary: &Path,
    tree: &Tree,
    locked: bool,
    report: &mut CollectReport,
) {
    if locked {
        if let Err(e) = git(primary, &["worktree", "unlock", &tree.path]) {
            report.refused.push(Refused {
                path: tree.path.clone(),
                error: format!("{e:#}"),
            });
            return;
        }
    }
    let branch = created_branch(tree);
    let Err(e) = remove_tree(primary, Path::new(&tree.path), branch) else {
        report.removed.push(tree.path.clone());
        return;
    };
    match e.downcast::<RemoveError>() {
        Ok(RemoveError::BranchKept { why, .. }) => {
            report.removed.push(tree.path.clone());
            report.branches_kept.push(KeptBranch {
                branch: tree.branch.clone(),
                why,
            });
        }
        Ok(refusal) => report.refused.push(Refused {
            path: tree.path.clone(),
            error: refusal.to_string(),
        }),
        Err(e) => report.refused.push(Refused {
            path: tree.path.clone(),
            error: format!("{e:#}"),
        }),
    }
}

/// The tree's branch when every origin saw it created; `None` otherwise, so
/// a branch that existed before an agent came is never deleted.
pub(super) fn created_branch(tree: &Tree) -> Option<&str> {
    let created = !tree.branch.is_empty() && tree.origins.iter().all(|o| o.branch_created);
    created.then_some(tree.branch.as_str())
}

/// Drop the record entries of the trees git no longer lists, so a tree made
/// later at the same path does not inherit their origins (D5, D7). With none to
/// drop it writes no file: the daemon collects in every registered project, and
/// one that does not ignore `.ralphy/` would show a change nobody made.
pub(super) fn forget_removed(start: &Path) -> Result<()> {
    let entries = entries(start)?;
    let primary = Path::new(primary_of(&entries)?);
    let listed = paths(&entries);
    if record::load(primary)
        .trees
        .keys()
        .all(|tree| listed.contains(tree))
    {
        return Ok(());
    }
    record::update(primary, |record| {
        record::drop_unlisted(record, &listed);
        Ok(())
    })
}
