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
use ralphy_daemon::autostart;
use ralphy_daemon::update_record::{self, Before, UpdateRecord, UpdateResult, Writer};
use ralphy_release::Channel;

use super::log::Log;
use crate::daemon::restart::started;
use crate::daemon::successor::{self, Successor};
use crate::tray::{self, login_choice};

/// Longer than the daemon's own fallback exit (20 s in `own_update.rs`), so a
/// daemon that exits late is still waited for.
const OLD_EXIT_TIMEOUT: Duration = Duration::from_secs(45);
/// How long the new daemon has to answer with its version.
const HEALTHY_TIMEOUT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(300);

/// Change the binary at `dest`. With `after`, the daemon with that pid stops by itself.
pub(super) fn run(dest: &Path, after: Option<u32>, channel: Channel) -> Result<ExitCode> {
    let store = ralphy_daemon::auth::store_dir()?;
    let mut log = Log::open(&store)?;
    // The record belongs to the update that runs: this one does not write it.
    let _turn =
        update_record::own_update(&store).inspect_err(|e| log.line(&format!("error: {e:#}")))?;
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
    let daemon = Successor::of(store);
    let old_version = daemon.version();
    let old = other_program(dest, &record.before);
    // The entry that starts the daemon at sign-in follows the program.
    let entry_moves = old.is_some() && record.before.autostart;
    let parked = put_in_place(dest, store, record, log)?;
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
            wait_until_healthy(&daemon, Some(&expected))
        },
        stop_new: &|| daemon.stop(),
        restore: &|| restore(dest, parked.as_deref()),
        run_old: &|| {
            if !daemon.runs() {
                daemon.start(old.as_deref().unwrap_or(dest))?;
            }
            wait_until_healthy(&daemon, old_version.as_deref())
        },
        restore_entry: &|| match &old {
            Some(old) if entry_moves => successor::register(old),
            _ => Ok(()),
        },
    };
    hand_over(&steps, &mut |line| log.line(line))?;
    remove_parked(parked.as_deref(), log);
    if let Err(e) = add_tray(dest, store, record.before.autostart) {
        log.line(&format!("warning: the Ralphy icon was not added: {e:#}"));
    }
    Ok(())
}

/// A Mac that another computer set up over SSH can have no tray, or a login entry with no app.
fn add_tray(dest: &Path, store: &Path, daemon_at_login: bool) -> Result<()> {
    let recorded = login_choice::load(store)?;
    if tray::belongs_after_update(autostart::login_system(), daemon_at_login, recorded) {
        successor::install_tray(dest)?;
    }
    Ok(())
}

/// Put this binary at `dest`, and give where the old one is parked.
fn put_in_place(
    dest: &Path,
    store: &Path,
    record: &mut UpdateRecord,
    log: &mut Log,
) -> Result<Option<PathBuf>> {
    let new = ralphy_proc_util::exe::running_exe()?;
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
    Ok(parked)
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
    /// Put the old binary back.
    restore: &'a dyn Fn() -> Result<()>,
    /// Start the old daemon when it does not run, and wait until it answers.
    run_old: &'a dyn Fn() -> Result<()>,
    /// Let the old program start at sign-in again.
    restore_entry: &'a dyn Fn() -> Result<()>,
}

/// Change the daemon. An error means that the new one does not run, and says what does.
fn hand_over(steps: &Steps<'_>, say: &mut dyn FnMut(&str)) -> Result<()> {
    let (failed, reason) = if let Err(e) = (steps.stop_old)() {
        ("the old version did not stop", format!("{e:#}"))
    } else {
        say("the daemon has stopped; starting the new version");
        let Err(e) = (steps.start_new)() else {
            return Ok(());
        };
        let reason = format!("{e:#}");
        say(&format!(
            "the new version did not start: {reason}; going back"
        ));
        if let Err(e) = (steps.stop_new)() {
            say(&format!("the new version did not stop: {e:#}"));
        }
        ("the new version did not start", reason)
    };
    let (back, mut reasons) = go_back(steps);
    reasons.insert(0, reason);
    bail!("{failed}. {back}. Reason: {}", reasons.join("; "))
}

/// Give the computer its old version again. Says what came back, and why the rest did not. No
/// step stops the next one: a computer with no daemon is the worst end.
fn go_back(steps: &Steps<'_>) -> (String, Vec<String>) {
    let binary = (steps.restore)();
    let daemon = (steps.run_old)();
    let entry = (steps.restore_entry)();
    let (mut said, mut reasons) = match daemon {
        Ok(()) => ("The old version is running again".to_owned(), Vec::new()),
        Err(e) => (
            "The old version did not start again".to_owned(),
            vec![format!("{e:#}")],
        ),
    };
    for (what, end) in [
        ("The old program file is not back", binary),
        ("It does not start by itself after a restart", entry),
    ] {
        if let Err(e) = end {
            said = format!("{said}. {what}");
            reasons.push(format!("{e:#}"));
        }
    }
    (said, reasons)
}

/// The daemon answers with the version `wanted`, or with any version when none is known
/// (ADR-0056 §13). A process id alone is no proof.
fn wait_until_healthy(daemon: &Successor, wanted: Option<&str>) -> Result<()> {
    let ended = || daemon.has_ended();
    healthy_within(HEALTHY_TIMEOUT, &ended, &|| daemon.version(), wanted)
}

fn healthy_within(
    limit: Duration,
    has_ended: &dyn Fn() -> bool,
    version: &dyn Fn() -> Option<String>,
    wanted: Option<&str>,
) -> Result<()> {
    let answers = || version().is_some_and(|v| wanted.is_none_or(|wanted| wanted == v));
    let mut ended = false;
    let settled = started(
        || {
            ended = has_ended();
            ended || answers()
        },
        limit,
        POLL,
    );
    if ended {
        bail!("it stopped when it started, see daemon.log");
    }
    if !settled {
        bail!("it did not answer within {} seconds", limit.as_secs());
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
