//! [`untrack`]: take tracked files out of the index and keep them on the disk.

use std::path::Path;

use anyhow::{Context, Result};

use super::{first, run_on_paths};
use crate::wording::WorkingTreeFailure;

/// What an [`untrack`] did — or why it refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UntrackOutcome {
    Untracked { paths: usize },
    NoPaths,
    NotTracked { path: String },
}

impl UntrackOutcome {
    /// Prose for a refusal, `None` when there was none.
    pub fn reason(&self) -> Option<String> {
        Some(match self {
            UntrackOutcome::Untracked { .. } => return None,
            UntrackOutcome::NoPaths => "cannot stop tracking: no paths were given".to_owned(),
            UntrackOutcome::NotTracked { path } => {
                format!("cannot stop tracking: git does not track {path}")
            }
        })
    }

    /// The catalog failure of a refusal that the ADE shows, `None` otherwise.
    pub fn failure(&self) -> Option<ralphy_wording::Failure> {
        match self {
            UntrackOutcome::NotTracked { path } => {
                Some(WorkingTreeFailure::NotTracked.failure_with(&[("path", path)]))
            }
            UntrackOutcome::Untracked { .. } | UntrackOutcome::NoPaths => None,
        }
    }
}

/// Stop tracking `paths`: `git rm --cached`, so the next commit removes them from the
/// repository and the files stay on the disk. The old commits still hold them.
///
/// A path git does not track is skipped, as [`super::stage`] skips a path outside the change
/// set; only a list with no tracked path is refused. Pathspecs are literal.
pub fn untrack(repo: &Path, paths: &[String]) -> Result<UntrackOutcome> {
    if paths.is_empty() {
        return Ok(UntrackOutcome::NoPaths);
    }
    let mut tracked = Vec::new();
    for path in paths {
        if ralphy_git_read::is_tracked(repo, Path::new(path))
            .with_context(|| format!("reading whether git tracks {path}"))?
        {
            tracked.push(path.clone());
        }
    }
    if tracked.is_empty() {
        return Ok(UntrackOutcome::NotTracked { path: first(paths) });
    }
    run_on_paths(
        repo,
        &["--literal-pathspecs", "rm", "--cached", "--quiet", "--"],
        &tracked,
        "untracking",
    )?;
    Ok(UntrackOutcome::Untracked {
        paths: tracked.len(),
    })
}
