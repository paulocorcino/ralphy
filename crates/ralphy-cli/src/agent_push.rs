//! Whether the agents that this process starts may push to another machine.
//! The choice lives in the environment, which every child inherits.

use std::path::Path;

use anyhow::{Context, Result};
use ralphy_core::git::{push_block, without_push_block, PUSH_BLOCK_ENV};
use ralphy_proc_util::RUN_PUSH_ENV;

/// Blocks the push of every child, or, when the repo `allowed` it, tells the
/// guard and the adapters so. Call it before the first thread starts.
// ADR-0072 D6, ADR-0093 D7.
pub(crate) fn settle(repo: &Path, allowed: bool) -> Result<()> {
    if allowed {
        set_before_threads(RUN_PUSH_ENV, "1");
        return Ok(());
    }
    let block = push_block(repo, inherited().as_deref())
        .context("blocking the push of the agents of this command")?;
    set_before_threads(PUSH_BLOCK_ENV, &block);
    Ok(())
}

/// Takes the block out of a daemon that an agent started: the operator pushes
/// from the daemon later. Call it before the first thread starts.
pub(crate) fn lift() {
    let Some(value) = inherited() else {
        return;
    };
    match without_push_block(&value) {
        Some(rest) => set_before_threads(PUSH_BLOCK_ENV, &rest),
        None => remove_before_threads(PUSH_BLOCK_ENV),
    }
}

fn inherited() -> Option<String> {
    std::env::var(PUSH_BLOCK_ENV).ok()
}

#[expect(
    clippy::disallowed_methods,
    reason = "every caller runs before the first thread starts, so no other thread reads \
              the environment while it changes"
)]
fn set_before_threads(name: &str, value: &str) {
    std::env::set_var(name, value);
}

/// Removes `name` from the environment of this process and its children.
#[expect(
    clippy::disallowed_methods,
    reason = "every caller runs before the first thread starts, so no other thread reads \
              the environment while it changes"
)]
pub(crate) fn remove_before_threads(name: &str) {
    std::env::remove_var(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    /// The block reaches the children of a run unless the repo allows a push,
    /// and a daemon started under it loses it.
    #[test]
    fn the_choice_of_the_repo_reaches_the_environment() {
        remove_before_threads(PUSH_BLOCK_ENV);
        remove_before_threads(RUN_PUSH_ENV);
        settle(here(), false).unwrap();
        assert!(inherited().is_some_and(|v| v.contains("ralphy-blocks-agent-push")));
        assert!(!ralphy_proc_util::run_agent_may_push());
        lift();
        assert_eq!(inherited(), None);
        settle(here(), true).unwrap();
        assert_eq!(inherited(), None);
        assert!(ralphy_proc_util::run_agent_may_push());
    }
}
