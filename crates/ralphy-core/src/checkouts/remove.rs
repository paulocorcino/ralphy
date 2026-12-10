//! The removal of a workbench worktree behind ADR-0063 §1's gates.

use std::path::Path;

use anyhow::Result;

use super::{
    base_of, branch_exists, entries, one_line, select_workbench, unlink_shares, WORKTREES_DIR,
};
use crate::git::raw;

/// Why [`remove`] refused, one variant per gate (ADR-0063 §1). Returned bare —
/// never under a `.context()` — so the CLI's stderr is the one line the daemon
/// relays and the picker shows verbatim.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RemoveError {
    #[error("no ADE worktree named '{name}'")]
    NotFound { name: String },
    #[error("worktree '{name}' is locked: unlock it first")]
    Locked { name: String },
    #[error("worktree '{name}' has uncommitted changes: commit or discard them first")]
    Dirty { name: String },
    #[error("removing worktree '{name}' failed: {detail}")]
    RemoveFailed { name: String, detail: String },
    /// The directory is gone; the branch was not `-d`-deletable and stays.
    #[error("removed worktree '{name}'; branch '{name}' kept: {why}")]
    BranchKept { name: String, why: String },
}

/// Remove the workbench worktree `<name>` and its branch, behind ADR-0063 §1's
/// gates in this order: locked (git's own word), dirty, then `worktree remove`
/// with no `--force`, then `branch -d` — never `-D`. Each gate is its own
/// [`RemoveError`]; when `-d` refuses, the directory is already gone and the
/// branch is kept, and the error says why. Infrastructure failures (a git
/// spawn) keep their anyhow context.
pub fn remove(start: &Path, name: &str) -> Result<()> {
    let entries = entries(start)?;
    let primary_path = entries[0].path.clone();
    let primary = Path::new(&primary_path);
    let not_found = || RemoveError::NotFound {
        name: name.to_owned(),
    };
    let Some((_, entry)) = select_workbench(&entries, &primary_path)
        .into_iter()
        .find(|(n, _)| n == name)
    else {
        return Err(not_found().into());
    };
    if entry.locked {
        return Err(RemoveError::Locked {
            name: name.to_owned(),
        }
        .into());
    }
    let path = Path::new(&entry.path);
    if !path.is_dir() {
        return Err(not_found().into());
    }
    if !crate::git::is_clean_ignoring_ralphy(path)? {
        return Err(RemoveError::Dirty {
            name: name.to_owned(),
        }
        .into());
    }
    let rel = format!("{WORKTREES_DIR}/{name}");
    let base = base_of(primary, name)?;
    // The shares first, by hand: `git worktree remove` follows a junction
    // into the primary's own directory and deletes it (measured on Windows,
    // 2026-09-16). A link that will not go is a refusal — never a removal
    // that might descend.
    let stuck = unlink_shares(path);
    if let Some(first) = stuck.first() {
        return Err(RemoveError::RemoveFailed {
            name: name.to_owned(),
            detail: format!("could not unlink a shared directory first: {first}"),
        }
        .into());
    }
    let out = raw(primary, &["worktree", "remove", &rel])?;
    if !out.status.success() {
        return Err(RemoveError::RemoveFailed {
            name: name.to_owned(),
            detail: one_line(&out.stderr),
        }
        .into());
    }
    // Only the branch `add` made is deleted: a branch the worktree was switched
    // to is the operator's own, and a branch already gone leaves nothing to do.
    if !branch_exists(primary, name)? {
        return Ok(());
    }
    let out = raw(primary, &["branch", "-d", name])?;
    if out.status.success() {
        return Ok(());
    }
    Err(RemoveError::BranchKept {
        name: name.to_owned(),
        why: branch_kept_why(primary, name, &base, &one_line(&out.stderr))?,
    }
    .into())
}

/// Phrase why `branch -d <name>` refused. `-d` checks merge against the
/// primary's HEAD, not the recorded base, so a branch with nothing of its own
/// can still be refused when the base moved on; one `merge-base --is-ancestor`
/// probe tells the two apart, and the message never claims commits that do not
/// exist. A refusal that is not about merging (the branch is checked out in
/// another tree, or is gone) relays git's own words.
fn branch_kept_why(primary: &Path, name: &str, base: &str, git_stderr: &str) -> Result<String> {
    if !git_stderr.contains("not fully merged") {
        return Ok(format!("git: {git_stderr}"));
    }
    let head_form =
        |detail: &str| format!("it is not merged into the primary's HEAD (git: {detail})");
    if base.is_empty() {
        return Ok(head_form(git_stderr));
    }
    let probe = raw(
        primary,
        &[
            "merge-base",
            "--is-ancestor",
            &format!("refs/heads/{name}"),
            base,
        ],
    )?;
    Ok(match probe.status.code() {
        Some(1) => format!("it has commits not on {base}"),
        Some(0) => head_form(git_stderr),
        _ => head_form(&one_line(&probe.stderr)),
    })
}
