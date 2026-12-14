//! The removal of one tree on the operator's request (ADR-0100 D12). It
//! refuses the primary, a Checkout and a tree whose origin is live. Without
//! [`Discard::Yes`], a tree of the operator goes only when it is clean and
//! unlocked (D7), and an Agent worktree takes the collector's safe removal.
//! With it, the operator has confirmed the loss of the tree's changes, and
//! only then does `--force` appear (D9 keeps it out of the collector). The
//! branch of an operator's tree always stays; an agent's goes with `-d` only.

use std::path::Path;

use anyhow::{bail, Result};

use super::collect::{created_branch, forget_removed, remove_finished, step, Step};
use super::{inventory, primary_of, CollectReport, KeepReason, Kept, KeptBranch, Mode, Refused};
use super::{Tree, TreeKind, TreeState};
use crate::checkouts::{entries, remove_tree, unlink_shares};
use crate::git::{git, raw};

/// Whether the operator confirmed that the tree's changes may be lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discard {
    No,
    Yes,
}

/// Remove the tree at `path` of the repo containing `start`, or in
/// [`Mode::DryRun`] report what that would do. A refused tree is an error.
pub fn remove_one(
    start: &Path,
    path: &Path,
    discard: Discard,
    mode: Mode,
) -> Result<CollectReport> {
    let entries = entries(start)?;
    let primary = Path::new(primary_of(&entries)?).to_path_buf();
    let Some(tree) = inventory(start)?
        .into_iter()
        .find(|t| same_tree(&t.path, path))
    else {
        bail!("no working tree of this repo is at {}", path.display());
    };
    refuse(&tree)?;
    let locked = entries.iter().any(|e| e.path == tree.path && e.locked);
    let mut report = CollectReport::default();
    match (plan(&tree, discard), mode) {
        (Plan::Keep(reason), _) => report.kept.push(Kept {
            path: tree.path,
            reason,
        }),
        (Plan::Prune, Mode::DryRun) => report.pruned.push(tree.path),
        (Plan::Remove | Plan::Discard | Plan::Operator | Plan::OperatorDiscard, Mode::DryRun) => {
            report.removed.push(tree.path);
        }
        (Plan::Prune, Mode::Apply) => {
            git(&primary, &["worktree", "prune"])?;
            report.pruned.push(tree.path);
        }
        (Plan::Remove, Mode::Apply) => remove_finished(&primary, &tree, locked, &mut report),
        (Plan::Discard, Mode::Apply) => discard_tree(&primary, &tree, locked, &mut report),
        (Plan::Operator, Mode::Apply) => remove_operator(&primary, &tree, locked, &mut report),
        (Plan::OperatorDiscard, Mode::Apply) => {
            discard_operator(&primary, &tree, locked, &mut report);
        }
    }
    if mode == Mode::Apply {
        forget_removed(start)?;
    }
    Ok(report)
}

/// What [`remove_one`] does with the tree.
enum Plan {
    Keep(KeepReason),
    Prune,
    Remove,
    /// Remove the tree with its pending changes or its unique commits.
    Discard,
    /// Remove a clean tree of the operator and keep its branch.
    Operator,
    /// Remove a tree of the operator with its changes and keep its branch.
    OperatorDiscard,
}

/// Refuse the primary, a Checkout and a live origin's tree.
fn refuse(tree: &Tree) -> Result<()> {
    let path = &tree.path;
    match tree.kind {
        TreeKind::Primary => bail!("refused: {path} is the main tree of the repo"),
        TreeKind::Checkout => bail!("refused: {path} is a Checkout, not an Agent worktree"),
        TreeKind::AgentWorktree if tree.state == TreeState::OriginLive => {
            bail!("refused: a run or a console that made {path} is still working")
        }
        TreeKind::Operator | TreeKind::AgentWorktree => Ok(()),
    }
}

/// The collector's step for the tree; with [`Discard::Yes`], a tree kept only
/// for its changes or its commits is removed too.
fn plan(tree: &Tree, discard: Discard) -> Plan {
    if tree.kind == TreeKind::Operator {
        return match (Path::new(&tree.path).is_dir(), discard) {
            (false, _) => Plan::Prune,
            (true, Discard::No) => Plan::Operator,
            (true, Discard::Yes) => Plan::OperatorDiscard,
        };
    }
    let safe = step(tree);
    let Step::Keep(reason @ (KeepReason::PendingChanges | KeepReason::UniqueCommits)) = safe else {
        return match safe {
            Step::Keep(reason) => Plan::Keep(reason),
            Step::Prune => Plan::Prune,
            Step::Remove => Plan::Remove,
        };
    };
    match discard {
        Discard::No => Plan::Keep(reason),
        Discard::Yes if Path::new(&tree.path).is_dir() => Plan::Discard,
        Discard::Yes => Plan::Prune,
    }
}

/// `git worktree remove --force` for this one tree, after its shared links
/// come off, then `branch -d` for a branch the agent created.
fn discard_tree(primary: &Path, tree: &Tree, locked: bool, report: &mut CollectReport) {
    if let Err(error) = force_remove(primary, tree, locked) {
        report.refused.push(Refused {
            path: tree.path.clone(),
            error: format!("{error:#}"),
        });
        return;
    }
    report.removed.push(tree.path.clone());
    let Some(branch) = created_branch(tree) else {
        return;
    };
    match raw(primary, &["branch", "-d", branch]) {
        Ok(out) if out.status.success() => {}
        Ok(out) => report.branches_kept.push(KeptBranch {
            branch: branch.to_owned(),
            why: format!("git: {}", String::from_utf8_lossy(&out.stderr).trim()),
        }),
        Err(error) => report.branches_kept.push(KeptBranch {
            branch: branch.to_owned(),
            why: format!("{error:#}"),
        }),
    }
}

/// The clean removal of the operator's tree: its lock is the operator's, so a
/// locked tree is refused, and its branch is never deleted.
fn remove_operator(primary: &Path, tree: &Tree, locked: bool, report: &mut CollectReport) {
    let removed = if locked {
        Err(anyhow::anyhow!(
            "the worktree is locked; unlock it with git first"
        ))
    } else {
        remove_tree(primary, Path::new(&tree.path), None)
    };
    match removed {
        Ok(()) => report.removed.push(tree.path.clone()),
        Err(error) => report.refused.push(Refused {
            path: tree.path.clone(),
            error: format!("{error:#}"),
        }),
    }
}

/// `git worktree remove --force` for the operator's tree, who confirmed the
/// loss; its branch is never deleted.
fn discard_operator(primary: &Path, tree: &Tree, locked: bool, report: &mut CollectReport) {
    match force_remove(primary, tree, locked) {
        Ok(()) => report.removed.push(tree.path.clone()),
        Err(error) => report.refused.push(Refused {
            path: tree.path.clone(),
            error: format!("{error:#}"),
        }),
    }
}

fn force_remove(primary: &Path, tree: &Tree, locked: bool) -> Result<()> {
    if locked {
        git(primary, &["worktree", "unlock", &tree.path])?;
    }
    // A shared link left in the tree could lead the removal into the
    // primary's own folders (measured on Windows, 2026-09-16).
    if let Some(first) = unlink_shares(Path::new(&tree.path)).first() {
        bail!("could not unlink a shared directory first: {first}");
    }
    git(primary, &["worktree", "remove", "--force", &tree.path])?;
    Ok(())
}

/// Whether git's path `listed` names the folder `wanted`: compared on
/// canonical paths, or as written with `/` when a folder is gone.
fn same_tree(listed: &str, wanted: &Path) -> bool {
    match (std::fs::canonicalize(listed), std::fs::canonicalize(wanted)) {
        (Ok(listed), Ok(wanted)) => listed == wanted,
        _ => spelled(Path::new(listed)) == spelled(wanted),
    }
}

fn spelled(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned()
}
