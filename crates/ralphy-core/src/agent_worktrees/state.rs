//! The facts that decide whether an Agent worktree is finished (ADR-0100 D8,
//! D9a), whether a tree is outside the root of the primary (D1), and the
//! last commit of a tree.

use std::path::Path;

use anyhow::{bail, Result};
use serde::Serialize;

use crate::git::raw;

/// Whether the tree at `tree` has a tracked or untracked change. Ralphy's own
/// `.ralphy/` files do not count.
pub(crate) fn pending_changes(tree: &Path) -> Result<bool> {
    Ok(!crate::git::is_clean_ignoring_ralphy(tree)?)
}

/// Whether `rev`, read in `dir`, has a commit that no other local branch and
/// no remote-tracking branch holds: removing the tree would lose it. The
/// tree's own branch `own_branch` (empty when detached) does not count.
pub(crate) fn unique_commits(dir: &Path, rev: &str, own_branch: &str) -> Result<bool> {
    // A pattern of `--exclude` before `--branches` names the branch without
    // `refs/heads/`, as git-rev-list(1) says; the full ref name matches nothing.
    let exclude = format!("--exclude={own_branch}");
    let mut args = vec!["rev-list", "--max-count=1", rev, "--not"];
    if !own_branch.is_empty() {
        args.push(&exclude);
    }
    args.extend(["--branches", "--remotes"]);
    let out = raw(dir, &args)?;
    if !out.status.success() {
        bail!(
            "`git rev-list {rev}` in {} failed: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(!out.stdout.iter().all(u8::is_ascii_whitespace))
}

/// Whether the process a lock reason names is alive (ADR-0100 D9a). A reason
/// with no readable `pid <n>`, or no reason at all, counts as alive.
pub(crate) fn lock_is_live(reason: Option<&str>) -> bool {
    reason
        .and_then(pid_in)
        .is_none_or(ralphy_proc_util::pid::pid_is_alive)
}

/// The number after the first `pid ` in `reason` that is followed by a digit.
fn pid_in(reason: &str) -> Option<u32> {
    reason.match_indices("pid ").find_map(|(at, word)| {
        let rest = reason.get(at + word.len()..)?;
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        rest.get(..end)?.parse().ok()
    })
}

/// Whether `tree` is outside the root `primary`, compared on canonical paths.
/// A path that cannot be canonicalized (its folder is gone) is compared as
/// written.
pub(crate) fn outside_root(tree: &Path, primary: &Path) -> bool {
    match (std::fs::canonicalize(tree), std::fs::canonicalize(primary)) {
        (Ok(tree), Ok(primary)) => !tree.starts_with(primary),
        _ => !tree.starts_with(primary),
    }
}

/// The commit a tree's HEAD names: what the operator reads to recognize it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Head {
    /// The short hash.
    pub hash: String,
    /// The first line of the commit message.
    pub subject: String,
    /// The committer date, RFC 3339.
    pub date: String,
}

/// The commit at HEAD of the tree at `tree`; `None` when its folder is gone
/// or its branch has no commit yet.
pub(crate) fn head_of(tree: &Path) -> Result<Option<Head>> {
    if !tree.is_dir() {
        return Ok(None);
    }
    let out = raw(tree, &["log", "-1", "--format=%h%x1f%cI%x1f%s", "HEAD"])?;
    // A branch with no commit makes `git log` fail; there is no head to show.
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.trim_end().splitn(3, '\u{1f}');
    let (Some(hash), Some(date), subject) = (parts.next(), parts.next(), parts.next()) else {
        bail!("`git log -1` in {} printed no commit", tree.display());
    };
    Ok(Some(Head {
        hash: hash.to_owned(),
        subject: subject.unwrap_or_default().to_owned(),
        date: date.to_owned(),
    }))
}
