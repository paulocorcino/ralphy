//! `ralphy update --handoff <pid>`: the update the ADE asked for (ADR-0056 §11).
//!
//! The daemon that started this process reads its output. This process downloads the release,
//! starts the new binary outside the process tree of the daemon, and prints the hand-over line
//! when that binary is in place. Then the daemon stops by itself, and the new binary starts
//! the next one.

use std::io::Write;
use std::process::ExitCode;

use anyhow::{bail, Result};
use ralphy_release::{Channel, Standing};

use super::log::Log;
use super::staged::{refuse_a_second, Until};
use super::{read_standing, stage_release};

pub(super) fn run(daemon_pid: u32, channel: Channel, force: bool) -> Result<ExitCode> {
    let store = ralphy_daemon::auth::store_dir()?;
    let mut log = Log::open(&store)?;
    log.line(&format!(
        "update requested by the daemon with pid {daemon_pid}"
    ));
    match take_over(daemon_pid, channel, force, &store, &mut log) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(e) => {
            log.line(&format!("error: {e:#}"));
            Err(e)
        }
    }
}

fn take_over(
    daemon_pid: u32,
    channel: Channel,
    force: bool,
    store: &std::path::Path,
    log: &mut Log,
) -> Result<()> {
    // The arguments that come back are the ones this daemon recorded, so the
    // record must be this daemon's.
    if ralphy_daemon::pidfile::read_in(store) != Some(daemon_pid) {
        bail!("the daemon store does not record pid {daemon_pid} as the running daemon");
    }
    refuse_a_second(store)?;
    let (_, standing) = read_standing(channel, force)?;
    let newest = match &standing {
        Standing::Behind(gap) => gap.first(),
        Standing::Level | Standing::Ahead | Standing::Unknown => None,
    };
    let Some(release) = newest else {
        bail!("there is no newer release to take");
    };
    let staged = stage_release(release, &mut |line| {
        log.line(line);
        print(line);
    })?;
    let mut hand_over = staged.start(store, channel, Some(daemon_pid))?;
    // The new binary writes its lines to the log by itself.
    hand_over.follow(Until::InPlace, &mut print)?;
    print(ralphy_daemon::release::HANDOFF_READY);
    Ok(())
}

/// A line for the daemon, which reads it at once.
fn print(line: &str) {
    let mut out = std::io::stdout().lock();
    if let Err(e) = writeln!(out, "{line}").and_then(|()| out.flush()) {
        tracing::debug!(error = %e, "the daemon does not read the update");
    }
}
