//! The two commands that another computer runs in the part file it wrote here:
//! `ralphy update --take-place` and `ralphy update --last` (ADR-0067, amendment of 2026-12-29,
//! V4). Other versions run them, so they change only by addition.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ralphy_daemon::update_record;
use ralphy_release::Channel;

use super::staged::{refuse_a_second, Staged, Until};

/// Start the hand-over outside this process tree, and follow it to its result. It goes on when
/// the connection that runs this command ends.
pub(super) fn run(channel: Channel) -> Result<()> {
    let store = ralphy_daemon::auth::store_dir()?;
    refuse_a_second(&store)?;
    let program = ralphy_proc_util::exe::running_exe()?;
    let dest = installed_beside(&program)?;
    let mut change = Staged { program, dest }.start(&store, channel, None)?;
    change.follow(Until::TheResult, &mut |line| outln!("{line}"))
}

fn installed_beside(part: &Path) -> Result<PathBuf> {
    let folder = part.parent().context("the binary has no folder")?;
    Ok(folder.join(format!("ralphy{}", std::env::consts::EXE_SUFFIX)))
}

pub(super) fn print_last() -> Result<()> {
    let store = ralphy_daemon::auth::store_dir()?;
    let last = update_record::read_in(&store)?;
    let line = serde_json::to_string(&last).context("serializing the update record")?;
    outln!("{line}");
    Ok(())
}
