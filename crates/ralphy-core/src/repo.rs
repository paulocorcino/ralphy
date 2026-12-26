//! Git access for the queue loop, behind a trait — the way [`IssueTracker`]
//! isolates `gh` — so the loop unit-tests against a fake without a real
//! on-disk repository. The `git::*` free functions stay the implementation
//! (and the CLI's direct interface); [`GitRepo`] is just the runner's view of
//! them with the repo root baked in.
//!
//! [`IssueTracker`]: crate::IssueTracker

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::agent_worktrees::{self, CollectReport, Mode, OriginId};
use crate::git;

/// The git operations the run lifecycle needs, with the repo root baked into
/// the implementor (mirroring [`GhTracker`]'s shape). Methods a fake rarely
/// cares about carry neutral defaults, so a test overrides only what it
/// scripts — the same stance as [`IssueTracker`]'s no-op defaults. As there,
/// a method that guards integrity gets no default.
///
/// [`GhTracker`]: crate::GhTracker
/// [`IssueTracker`]: crate::IssueTracker
pub trait Repo {
    /// The branch HEAD is on (`"HEAD"` when detached).
    fn current_branch(&self) -> Result<String>;

    /// The current HEAD commit SHA.
    fn head_sha(&self) -> Result<String>;

    /// The project identity key (ADR-0008 D7): `owner/repo` or a path-hash
    /// fallback. Always non-empty.
    fn project_slug(&self) -> String;

    /// Whether `branch` is a local branch with a commit that HEAD does not
    /// have. Required: a repo that answered without asking would pass every
    /// closed blocker (ADR-0045).
    fn branch_is_off_head(&self, branch: &str) -> Result<bool>;

    /// Best-effort `git fetch origin`; a missing remote is not fatal.
    fn fetch_origin(&self) -> Result<()> {
        Ok(())
    }

    /// Clean ignoring anything under `.ralphy/`.
    fn is_clean_ignoring_ralphy(&self) -> Result<bool> {
        Ok(true)
    }

    /// Whether `refname` resolves to a commit.
    fn commitish_exists(&self, refname: &str) -> bool {
        let _: &str = refname;
        true
    }

    fn checkout_new_branch(&self, branch: &str, base: &str) -> Result<()> {
        let _: (&str, &str) = (branch, base);
        Ok(())
    }

    /// Switch to `refname`, discarding uncommitted tracked changes.
    fn checkout_force(&self, refname: &str) -> Result<()> {
        let _: &str = refname;
        Ok(())
    }

    fn delete_branch(&self, branch: &str) -> Result<()> {
        let _: &str = branch;
        Ok(())
    }

    /// Create a lightweight local tag at `target` (the pre-run undo marker).
    fn tag(&self, name: &str, target: &str) -> Result<()> {
        let _: (&str, &str) = (name, target);
        Ok(())
    }

    fn delete_tag(&self, name: &str) -> Result<()> {
        let _: &str = name;
        Ok(())
    }

    /// Number of commits in `range` (e.g. `base..branch`).
    fn rev_list_count(&self, range: &str) -> Result<usize> {
        let _: &str = range;
        Ok(0)
    }

    /// One-line log entries over `range`, one per commit.
    fn log_oneline(&self, range: &str) -> Result<Vec<String>> {
        let _: &str = range;
        Ok(Vec::new())
    }

    /// `git config user.email` — the ledger's actor key (ADR-0008 D7).
    fn user_email(&self) -> Option<String> {
        None
    }

    /// `git config user.name` — the actor's display name (ADR-0008 D7).
    fn user_name(&self) -> Option<String> {
        None
    }

    /// Note the working trees and branches as the run `run_id` of the agent
    /// `vendor` starts (ADR-0100 D5).
    fn open_worktree_origin(&self, run_id: &str, vendor: &str) -> Result<()> {
        let _: (&str, &str) = (run_id, vendor);
        Ok(())
    }

    /// Record the trees the run `run_id` made, then collect the finished
    /// Agent worktrees (ADR-0100 D5, D10).
    fn close_worktree_origin_and_collect(&self, run_id: &str) -> Result<CollectReport> {
        let _: &str = run_id;
        Ok(CollectReport::default())
    }

    /// The paths, in git's spelling, of the working trees outside the root of
    /// the primary: the list the end-of-item check compares (ADR-0100 D6).
    fn worktree_paths(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
}

/// The production [`Repo`]: the `git::*` free functions over a fixed root.
#[derive(Debug)]
pub struct GitRepo {
    repo_root: PathBuf,
}

impl GitRepo {
    pub fn new(repo_root: impl AsRef<Path>) -> Self {
        Self {
            repo_root: repo_root.as_ref().to_path_buf(),
        }
    }
}

impl Repo for GitRepo {
    fn current_branch(&self) -> Result<String> {
        git::current_branch(&self.repo_root)
    }

    fn head_sha(&self) -> Result<String> {
        git::head_sha(&self.repo_root)
    }

    fn project_slug(&self) -> String {
        git::project_slug(&self.repo_root)
    }

    fn branch_is_off_head(&self, branch: &str) -> Result<bool> {
        git::branch_is_off_head(&self.repo_root, branch)
    }

    fn fetch_origin(&self) -> Result<()> {
        git::fetch_origin(&self.repo_root)
    }

    fn is_clean_ignoring_ralphy(&self) -> Result<bool> {
        git::is_clean_ignoring_ralphy(&self.repo_root)
    }

    fn commitish_exists(&self, refname: &str) -> bool {
        git::commitish_exists(&self.repo_root, refname)
    }

    fn checkout_new_branch(&self, branch: &str, base: &str) -> Result<()> {
        git::checkout_new_branch(&self.repo_root, branch, base)
    }

    fn checkout_force(&self, refname: &str) -> Result<()> {
        git::checkout_force(&self.repo_root, refname)
    }

    fn delete_branch(&self, branch: &str) -> Result<()> {
        git::delete_branch(&self.repo_root, branch)
    }

    fn tag(&self, name: &str, target: &str) -> Result<()> {
        git::tag(&self.repo_root, name, target)
    }

    fn delete_tag(&self, name: &str) -> Result<()> {
        git::delete_tag(&self.repo_root, name)
    }

    fn rev_list_count(&self, range: &str) -> Result<usize> {
        git::rev_list_count(&self.repo_root, range)
    }

    fn log_oneline(&self, range: &str) -> Result<Vec<String>> {
        git::log_oneline(&self.repo_root, range)
    }

    fn user_email(&self) -> Option<String> {
        git::user_email(&self.repo_root)
    }

    fn user_name(&self) -> Option<String> {
        git::user_name(&self.repo_root)
    }

    fn open_worktree_origin(&self, run_id: &str, vendor: &str) -> Result<()> {
        let origin = OriginId::Run(run_id.to_owned());
        agent_worktrees::open_origin(&self.repo_root, &origin, vendor, std::process::id())
    }

    fn close_worktree_origin_and_collect(&self, run_id: &str) -> Result<CollectReport> {
        let origin = OriginId::Run(run_id.to_owned());
        agent_worktrees::close_origin(&self.repo_root, &origin)?;
        agent_worktrees::collect(&self.repo_root, Mode::Apply)
    }

    fn worktree_paths(&self) -> Result<Vec<String>> {
        let trees = agent_worktrees::inventory(&self.repo_root)?;
        Ok(trees
            .into_iter()
            .filter(|tree| tree.outside_root)
            .map(|tree| tree.path)
            .collect())
    }
}
