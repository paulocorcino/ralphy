//! The end-of-item check (ADR-0100 D6): an item whose agent left a working
//! tree outside the root of the primary ends non-green, with the tree's path as
//! its reason, and the queue goes on. The tree is not removed: it can hold work.
//! The repo setting `worktree.allow_outside` turns the check off (D3).

use tracing::warn;

use super::{result, Early, QueueRun};
use crate::runner::{IssueResult, ResultStatus, SkipReason};
use crate::{Repo, Settings};

impl QueueRun<'_> {
    /// The trees outside the root as the item starts; `None` when the repo
    /// allows them or git cannot list them, which turns the check off for the
    /// item. Read before execute, so the agent cannot turn the setting on for
    /// its own item.
    pub(super) fn trees_outside_before(&self) -> Option<Vec<String>> {
        let allowed = Settings::load(self.cx.ws).is_ok_and(|s| s.worktree.allow_outside());
        if allowed {
            return None;
        }
        trees_outside(self.cx.repo, "before")
    }

    /// Fail the item when a tree outside the root is new since `before`. A
    /// failed listing is logged and passes: the check never turns an item red
    /// on its own error.
    pub(super) fn check_trees_outside(
        &mut self,
        number: u64,
        before: Option<&[String]>,
    ) -> Result<(), Early> {
        let Some(before) = before else {
            return Ok(());
        };
        let Some(after) = trees_outside(self.cx.repo, "after") else {
            return Ok(());
        };
        let Some(path) = after.into_iter().find(|p| !before.contains(p)) else {
            return Ok(());
        };
        crate::emit::agent_worktree_outside(number, &path);
        self.worked.push(IssueResult {
            skip: Some(SkipReason::AgentWorktreeOutside { path }),
            ..result(number, ResultStatus::Skipped)
        });
        Err(Early::Next)
    }
}

/// The trees outside the root, or `None` with a log line when git cannot
/// list them; `when` says if the item's execute is to come or done.
fn trees_outside(repo: &dyn Repo, when: &str) -> Option<Vec<String>> {
    match repo.worktree_paths() {
        Ok(paths) => Some(paths),
        Err(e) => {
            warn!(when, error = %format!("{e:#}"), "could not list the working trees of the item");
            None
        }
    }
}
