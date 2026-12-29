//! `ralphy update --apply <path>`: the new binary puts itself in place of the old one, starts
//! the daemon again, and goes back when that daemon is not healthy (ADR-0056 §13).
//!
//! It runs outside the process tree of the daemon, and no terminal reads it: it writes to
//! `update.log`, and the update record holds its result. Other versions start it and read that
//! record, so its arguments change only by addition.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ralphy_daemon::update_record::{Before, UpdateRecord, UpdateResult, Writer};
use ralphy_release::Channel;

use super::log::Log;
use crate::daemon::restart::started;
use crate::daemon::successor::{self, Successor};

/// Longer than the daemon's own fallback exit (20 s in `api_update.rs`), so a
/// daemon that exits late is still waited for.
const OLD_EXIT_TIMEOUT: Duration = Duration::from_secs(45);
/// How long the new daemon has to answer with its version.
const HEALTHY_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(300);

/// Change the binary at `dest`. With `after`, the daemon with that pid stops by itself.
pub(super) fn run(dest: &Path, after: Option<u32>, channel: Channel) -> Result<ExitCode> {
    let store = ralphy_daemon::auth::store_dir()?;
    let mut log = Log::open(&store)?;
    let mut record = UpdateRecord {
        expected: ralphy_daemon::VERSION.to_owned(),
        before: successor::before(&store),
        writer: Writer::this_process(),
        in_place: false,
        result: None,
    };
    record.write_in(&store)?;
    let result = change(dest, after, &store, &mut record, &mut log);
    let why = result.err().map(|e| format!("{e:#}"));
    match &why {
        None => log.line(&format!("now on {}", record.expected)),
        Some(why) => log.line(&format!("error: {why}")),
    }
    let healthy = why.is_none();
    record.result = Some(UpdateResult { healthy, why });
    record.write_in(&store)?;
    // Only now: a peer that fails to update must never cost this computer its daemon.
    #[cfg(windows)]
    if healthy && after.is_some() {
        super::wsl::update_peers(channel, &mut |line| log.line(line));
    }
    #[cfg(not(windows))]
    let _: Channel = channel;
    Ok(if healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn change(
    dest: &Path,
    after: Option<u32>,
    store: &Path,
    record: &mut UpdateRecord,
    log: &mut Log,
) -> Result<()> {
    let new = ralphy_proc_util::exe::running_exe()?;
    let daemon = Successor::of(store);
    let old = other_program(dest, &record.before);
    // The entry that starts the daemon at sign-in follows the program.
    let entry_moves = old.is_some() && record.before.autostart;
    let parked = crate::install::replace_binary(dest, &new)?;
    if let (Some(from), Some(to)) = (new.parent(), dest.parent()) {
        if let Err(e) = crate::install::place_companions(from, to) {
            log.line(&format!("warning: {e:#}"));
        }
    }
    record.in_place = true;
    if let Err(e) = record.write_in(store) {
        restore(dest, parked.as_deref())?;
        return Err(e);
    }
    log.line(&format!("replaced {}", dest.display()));
    if record.before.program.is_none() {
        log.line("no daemon was running");
        remove_parked(parked.as_deref(), log);
        return Ok(());
    }
    let expected = record.expected.clone();
    let steps = Steps {
        stop_old: &|| {
            if entry_moves {
                successor::register(dest)?;
            }
            after.map_or_else(|| daemon.stop(), wait_for_exit)
        },
        start_new: &|| {
            daemon.start(dest)?;
            wait_until_healthy(&daemon, &expected)
        },
        stop_new: &|| daemon.stop(),
        restore: &|| {
            restore(dest, parked.as_deref())?;
            match &old {
                Some(old) if entry_moves => successor::register(old),
                _ => Ok(()),
            }
        },
        start_old: &|| daemon.start(old.as_deref().unwrap_or(dest)),
    };
    hand_over(&steps, &mut |line| log.line(line))?;
    remove_parked(parked.as_deref(), log);
    Ok(())
}

/// The program of the old daemon, when it is another file than `dest`: a host can run its
/// daemon from a development checkout.
fn other_program(dest: &Path, before: &Before) -> Option<PathBuf> {
    let old = before.program.as_ref()?;
    (!same_file(old, dest)).then(|| old.clone())
}

fn same_file(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(a) == real(b)
}

/// What the hand-over does to processes and files, given as closures so a test starts no
/// daemon.
struct Steps<'a> {
    stop_old: &'a dyn Fn() -> Result<()>,
    /// Start the new daemon, and wait until it is healthy.
    start_new: &'a dyn Fn() -> Result<()>,
    stop_new: &'a dyn Fn() -> Result<()>,
    /// Put the old binary back, and its autostart entry.
    restore: &'a dyn Fn() -> Result<()>,
    start_old: &'a dyn Fn() -> Result<()>,
}

/// Change the daemon. An error means that the new one does not run, and says what does.
fn hand_over(steps: &Steps<'_>, say: &mut dyn FnMut(&str)) -> Result<()> {
    if let Err(e) = (steps.stop_old)() {
        (steps.restore)().context("restoring the previous binary")?;
        return Err(e.context("the previous version still runs"));
    }
    say("the daemon has stopped; starting the new version");
    let Err(failed) = (steps.start_new)() else {
        return Ok(());
    };
    let failed = format!("{failed:#}");
    say(&format!("{failed}; going back"));
    if let Err(e) = (steps.stop_new)() {
        say(&format!("the new version did not stop: {e:#}"));
    }
    (steps.restore)().with_context(|| format!("{failed}; restoring the previous binary"))?;
    (steps.start_old)().with_context(|| format!("{failed}; starting the previous version"))?;
    bail!("{failed}; the previous version runs again")
}

/// The daemon answers with `expected` (ADR-0056 §13). A process id alone is no proof.
fn wait_until_healthy(daemon: &Successor, expected: &str) -> Result<()> {
    let answers = || daemon.version().as_deref() == Some(expected);
    let mut ended = false;
    let settled = started(
        || {
            ended = daemon.has_ended();
            ended || answers()
        },
        HEALTHY_TIMEOUT,
        POLL,
    );
    if ended {
        bail!("the new version stopped at its start: see daemon.log");
    }
    if !settled {
        bail!(
            "the new version did not answer within {} seconds",
            HEALTHY_TIMEOUT.as_secs()
        );
    }
    Ok(())
}

fn wait_for_exit(pid: u32) -> Result<()> {
    let gone = || !ralphy_proc_util::pid::pid_is_alive(pid);
    if !started(gone, OLD_EXIT_TIMEOUT, POLL) {
        bail!(
            "the daemon (pid {pid}) did not stop within {} seconds",
            OLD_EXIT_TIMEOUT.as_secs()
        );
    }
    Ok(())
}

/// Move the new binary aside and put the old one back at `dest`. A rename, not a delete: on
/// Windows a file that still runs can be renamed.
fn restore(dest: &Path, parked: Option<&Path>) -> Result<()> {
    let mut failed = dest.as_os_str().to_owned();
    failed.push(".failed");
    let failed = PathBuf::from(failed);
    if failed.exists() {
        std::fs::remove_file(&failed).with_context(|| format!("removing {}", failed.display()))?;
    }
    std::fs::rename(dest, &failed).with_context(|| format!("moving {} aside", dest.display()))?;
    let Some(parked) = parked else {
        return Ok(());
    };
    std::fs::rename(parked, dest)
        .with_context(|| format!("putting {} back at {}", parked.display(), dest.display()))
}

fn remove_parked(parked: Option<&Path>, log: &mut Log) {
    let Some(parked) = parked else {
        return;
    };
    // On Windows a `ralphy update` in a terminal still runs from it: the next update removes it.
    if std::fs::remove_file(parked).is_err() {
        let line = format!("the previous binary is parked at {}", parked.display());
        log.line(&line);
    }
}

#[cfg(test)]
mod tests;
