//! `ralphy tray`: the tray of this account, given the owner of each fact as a
//! hook. The tray computes no fact itself (ADR-0097 D1, docs/ARCHITECTURE.md §7).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, Result};
use clap::Args;
use ralphy_daemon::{auth, pidfile};
use ralphy_tray::{Consoles, Hooks, Options};

use crate::daemon::confirm::{self, Sessions};
use crate::daemon::{self, describe, restart, stop};

/// The arguments of `ralphy tray`.
#[derive(Args)]
pub(crate) struct TrayArgs {
    /// Open no ADE window when the daemon answers: the tray an update starts again.
    #[arg(long, hide = true)]
    no_window: bool,
}

/// Run the tray until Quit.
pub(crate) fn run(args: &TrayArgs) -> Result<()> {
    let store = auth::store_dir()?;
    let port = daemon::daemon_port(&store);
    let installed = installed_path(&ralphy_proc_util::exe::running_exe()?);
    daemon::init_tracing();
    ralphy_tray::run(
        hooks(store, port, installed),
        Options {
            open_on_start: !args.no_window,
            has_dialog: ralphy_tray::has_dialog(),
            promote: cfg!(windows),
        },
    )
}

/// The owner of each fact the tray reads or changes.
fn hooks(store: PathBuf, port: u16, installed: PathBuf) -> Hooks {
    let (probe_store, consoles_store) = (store.clone(), store.clone());
    let (start_store, stop_store) = (store.clone(), store.clone());
    let start_from = installed.clone();
    Hooks {
        answers: Box::new(move || describe::answers(&probe_store, port)),
        consoles: Box::new(move || open_consoles(confirm::fetch_sessions(&consoles_store, port))),
        start: Box::new(move || start(&start_from, &start_store)),
        stop: Box::new(move || stop_daemon(&stop_store)),
        url: daemon::ade_address(port),
        store,
        installed,
        spawn_detached: Box::new(spawn_tray),
    }
}

/// Start a tray with no console and outside the job of this one, as the daemon starts.
fn spawn_tray(program: &Path, args: &[&str]) -> Result<()> {
    spawn_quiet(program, args)
        .map(drop)
        .with_context(|| format!("starting {} {}", program.display(), args.join(" ")))
}

fn quiet_command(program: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(windows)]
fn spawn_quiet(program: &Path, args: &[&str]) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;

    let spawn = |flags: u32| quiet_command(program, args).creation_flags(flags).spawn();
    restart::spawn_outside_job("the tray", spawn)
}

#[cfg(not(windows))]
fn spawn_quiet(program: &Path, args: &[&str]) -> std::io::Result<Child> {
    quiet_command(program, args).spawn()
}

/// The program the daemon starts from: the running one, or the installed file
/// when an update parked the running one as `.old` (ADR-0097 D16).
fn installed_path(running: &Path) -> PathBuf {
    match running.file_name() {
        Some(name) => running.with_file_name(restart::unparked(&name.to_string_lossy())),
        None => running.to_owned(),
    }
}

/// Start a detached daemon with the arguments the last one was started with.
fn start(installed: &Path, store: &Path) -> Result<()> {
    let args = restart::effective(&pidfile::read_args_in(store));
    restart::spawn_detached(installed, &args, store).map(drop)
}

/// The consoles a stop would close, from the session list `daemon stop` reads.
fn open_consoles(sessions: Sessions) -> Consoles {
    match sessions {
        Sessions::NoDaemon | Sessions::None => Consoles::None,
        Sessions::Open(open) if open.is_empty() => Consoles::None,
        Sessions::Open(open) => Consoles::Open(open.len()),
        Sessions::Unknown => Consoles::Unknown,
    }
}

/// Stop the daemon through its owner. The tray asked before consoles close.
fn stop_daemon(store: &Path) -> Result<()> {
    let stopped = stop::stop_through_owner(store)?;
    tracing::info!(?stopped, "the tray stopped the daemon");
    Ok(())
}

#[cfg(test)]
mod tests;
