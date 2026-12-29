//! A verified release next to the binary it replaces, and the start of its hand-over
//! (ADR-0056 §13).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ralphy_daemon::update_record::{self, UpdateRecord, Writer};
use ralphy_release::Channel;

use super::log::Reader;

/// The folder of the new files, next to the old binary: nothing runs from a folder for
/// temporary files, which an antivirus watches.
const FOLDER: &str = ".ralphy-update";
/// How long the new binary has to write its update record.
const START_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(200);

/// The new binary, ready to run.
pub(super) struct Staged {
    pub(super) program: PathBuf,
    /// The binary it replaces.
    pub(super) dest: PathBuf,
}

/// The empty folder for the files that replace `dest`.
pub(super) fn empty_folder(dest: &Path) -> Result<PathBuf> {
    let parent = dest.parent().context("the binary has no folder")?;
    let folder = parent.join(FOLDER);
    match std::fs::remove_dir_all(&folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("emptying {}", folder.display()))
        }
        _ => Ok(folder),
    }
}

/// Refuse a second update of `store` while one runs.
pub(super) fn refuse_a_second(store: &Path) -> Result<()> {
    if update_record::in_progress_in(store) {
        bail!("another update of this computer is running");
    }
    Ok(())
}

/// How far a follower waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Until {
    /// The new binary is in place: the daemon can stop.
    InPlace,
    /// The update ended.
    TheResult,
}

/// A started hand-over, and what it wrote so far.
pub(super) struct HandOver {
    store: PathBuf,
    /// The record of an earlier update, which is not this one.
    earlier: Option<Writer>,
    log: Reader,
}

impl Staged {
    /// Start the new binary outside this process tree, to put itself at `dest`. With `after`,
    /// it waits for the daemon with that pid to stop.
    pub(super) fn start(
        &self,
        store: &Path,
        channel: Channel,
        after: Option<u32>,
    ) -> Result<HandOver> {
        let earlier = read_record(store).map(|record| record.writer);
        let log = Reader::from_here(store);
        let mut args = vec!["update".into(), "--apply".into(), self.dest.clone().into()];
        args.extend(["--channel".into(), channel.to_string().into()]);
        if let Some(pid) = after {
            args.extend(["--after".into(), pid.to_string().into()]);
        }
        detach(&self.program, &args, store)
            .with_context(|| format!("starting {}", self.program.display()))?;
        Ok(HandOver {
            store: store.to_path_buf(),
            earlier,
            log,
        })
    }
}

impl HandOver {
    /// Give each new line of the log to `say`, until the update is that far. An error is the
    /// reason why the new version does not run.
    pub(super) fn follow(&mut self, until: Until, say: &mut dyn FnMut(&str)) -> Result<()> {
        if !crate::daemon::restart::started(|| self.record().is_some(), START_TIMEOUT, POLL) {
            // A new binary that refuses to start its update says why there.
            for line in self.log.new_lines() {
                say(&line);
            }
            bail!("the new version did not start its update");
        }
        loop {
            // Before the lines: a result is written after the last of them.
            let record = self.record();
            for line in self.log.new_lines() {
                say(&line);
            }
            if let Some(end) = record.and_then(|record| reached(&record, until)) {
                return end;
            }
            std::thread::sleep(POLL);
        }
    }

    fn record(&self) -> Option<UpdateRecord> {
        read_record(&self.store).filter(|record| Some(&record.writer) != self.earlier.as_ref())
    }
}

/// A record that cannot be read counts as none: the follower reads it again.
fn read_record(store: &Path) -> Option<UpdateRecord> {
    update_record::read_in(store).unwrap_or_else(|e| {
        tracing::debug!(error = %format!("{e:#}"), "no update record");
        None
    })
}

/// The end of the wait, when `record` is as far as `until` or will go no further.
fn reached(record: &UpdateRecord, until: Until) -> Option<Result<()>> {
    if let Some(result) = &record.result {
        let why = result.why.clone().unwrap_or_default();
        return Some(if result.healthy {
            Ok(())
        } else {
            Err(anyhow::Error::msg(why))
        });
    }
    if until == Until::InPlace && record.in_place {
        return Some(Ok(()));
    }
    (!record.in_progress()).then(|| {
        Err(anyhow::Error::msg(
            "the update ended before it was complete",
        ))
    })
}

#[cfg(windows)]
fn detach(program: &Path, args: &[std::ffi::OsString], _store: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;

    crate::daemon::restart::spawn_outside_job("the update", |flags| {
        quiet(Command::new(program).args(args))
            .creation_flags(flags)
            .spawn()
    })?;
    Ok(())
}

/// A child of the unit of the daemon ends with that unit, in its own session too: measured
/// 2026-12-29 with systemd 249. So systemd starts it, as a unit of its own.
#[cfg(unix)]
fn detach(program: &Path, args: &[std::ffi::OsString], store: &Path) -> Result<()> {
    if crate::daemon::successor::unit_runs(store) {
        // The unit of the update writes the unit of the daemon, which keeps the PATH it sees.
        let mut path = std::ffi::OsString::from("--setenv=PATH=");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let status = Command::new("systemd-run")
            .args(["--user", "--collect", "--quiet"])
            .arg(path)
            .arg(program)
            .args(args)
            .status()
            .context("running systemd-run")?;
        if !status.success() {
            bail!("systemd-run failed ({status})");
        }
        return Ok(());
    }
    let mut command = Command::new(program);
    ralphy_proc_util::own_session(quiet(command.args(args)));
    command.spawn()?;
    Ok(())
}

fn quiet(command: &mut Command) -> &mut Command {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
}

#[cfg(test)]
mod tests;
