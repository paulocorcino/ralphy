//! The local branches of a repo, for the branch switcher of the workbench.

use std::path::Path;

use anyhow::{bail, Result};

use super::{git, raw};

/// The repo's local branch names, newest last commit first. Backs the
/// workbench branch switcher (issue #199): robust enumeration needs git (packed
/// refs, worktrees), so the CLI owns it and the daemon reads it via `branch list`.
pub fn local_branches(repo: &Path) -> Result<Vec<String>> {
    Ok(local_branches_held(repo)?
        .into_iter()
        .map(|b| b.name)
        .collect())
}

/// A local branch and the worktree that has it checked out, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBranch {
    pub name: String,
    /// The absolute path of the worktree that holds the branch, as git prints
    /// it (forward slashes on Windows). `None` when no worktree holds it.
    pub worktree: Option<String>,
    /// When its last commit was made (RFC 3339); `None` when git gave none.
    pub committed: Option<String>,
}

/// [`local_branches`] plus the worktree that holds each branch. Git refuses to
/// check out a branch that another worktree holds, so the branch switcher
/// needs the holder. `%(worktreepath)` exists since git 2.23.
pub fn local_branches_held(repo: &Path) -> Result<Vec<LocalBranch>> {
    // NUL separates the fields: neither a ref name nor a path can hold it.
    let out = git(
        repo,
        &[
            "branch",
            "--sort=-committerdate",
            "--format=%(refname:short)%00%(worktreepath)%00%(committerdate:iso-strict)",
        ],
    )?;
    Ok(out.lines().filter_map(branch_of_line).collect())
}

/// One line of [`local_branches_held`]'s `git branch`, or `None` for a blank.
fn branch_of_line(line: &str) -> Option<LocalBranch> {
    let mut fields = line.split('\0').map(str::trim);
    let name = fields.next().filter(|n| !n.is_empty())?;
    let mut field = || fields.next().filter(|f| !f.is_empty()).map(str::to_owned);
    let worktree = field();
    let committed = field();
    Some(LocalBranch {
        name: name.to_owned(),
        worktree,
        committed,
    })
}

/// The repo's default branch: the one `origin/HEAD` names, else `main`, else
/// `master`, else none.
pub fn default_branch(repo: &Path) -> Result<Option<String>> {
    let args = [
        "symbolic-ref",
        "--quiet",
        "--short",
        "refs/remotes/origin/HEAD",
    ];
    let out = raw(repo, &args)?;
    // Measured with git 2.50: exit 1 when `origin/HEAD` is not set.
    match out.status.code() {
        Some(0) => {
            let head = String::from_utf8_lossy(&out.stdout);
            if let Some(name) = head.trim().strip_prefix("origin/") {
                return Ok(Some(name.to_owned()));
            }
        }
        Some(1) => {}
        _ => bail!(
            "`git {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
    for name in ["main", "master"] {
        if ref_exists(repo, &format!("refs/heads/{name}"))? {
            return Ok(Some(name.to_owned()));
        }
    }
    Ok(None)
}

/// The local branches already merged into `default`: into its `origin` copy
/// when there is one, because a local branch that was not pulled would hide
/// the latest merges.
pub fn merged_branches(repo: &Path, default: &str) -> Result<Vec<String>> {
    let remote = format!("refs/remotes/origin/{default}");
    let target = if ref_exists(repo, &remote)? {
        remote
    } else {
        format!("refs/heads/{default}")
    };
    let out = git(
        repo,
        &["branch", "--merged", &target, "--format=%(refname:short)"],
    )?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Whether the full ref `name` exists. `show-ref --verify --quiet` exits 1 for
/// a missing ref; any other failure is an error.
pub(crate) fn ref_exists(repo: &Path, name: &str) -> Result<bool> {
    let out = raw(repo, &["show-ref", "--verify", "--quiet", name])?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!(
            "probing {name} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
}

/// True when `branch` is a local branch with a commit that HEAD does not have.
/// A branch that does not exist here has none.
pub fn branch_is_off_head(repo: &Path, branch: &str) -> Result<bool> {
    let refname = format!("refs/heads/{branch}");
    if !ref_exists(repo, &refname)? {
        return Ok(false);
    }
    let probe = raw(repo, &["merge-base", "--is-ancestor", &refname, "HEAD"])?;
    match probe.status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => bail!(
            "comparing {refname} with HEAD failed: {}",
            String::from_utf8_lossy(&probe.stderr).trim()
        ),
    }
}
