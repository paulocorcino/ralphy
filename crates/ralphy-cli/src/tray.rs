//! `ralphy tray`: the tray of this account, given the owner of each fact as a
//! hook. The tray computes no fact itself (ADR-0097 D1, docs/ARCHITECTURE.md §7).

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use clap::Args;
use ralphy_daemon::{auth, pidfile};
use ralphy_tray::{Hooks, Options};

use crate::daemon::confirm::{self, Sessions};
use crate::daemon::{self, describe, restart, stop};

/// The arguments of `ralphy tray`: none yet.
#[derive(Args)]
pub(crate) struct TrayArgs {}

/// Run the tray until Quit.
pub(crate) fn run(_args: &TrayArgs) -> Result<()> {
    let store = auth::store_dir()?;
    let port = daemon::daemon_port(&store);
    let installed = installed_path(&ralphy_proc_util::exe::running_exe()?);
    daemon::init_tracing();
    ralphy_tray::run(
        hooks(store, port, installed),
        Options {
            open_on_start: true,
        },
    )
}

/// The owner of each fact the tray reads or changes.
fn hooks(store: PathBuf, port: u16, installed: PathBuf) -> Hooks {
    let (probe_store, start_store, stop_store) = (store.clone(), store.clone(), store.clone());
    Hooks {
        answers: Box::new(move || describe::answers(&probe_store, port)),
        start: Box::new(move || start(&installed, &start_store)),
        stop: Box::new(move || stop_without_consoles(&stop_store, port)),
        url: daemon::ade_address(port),
        store,
    }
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

/// Stop the daemon through its owner, unless consoles would close. The tray
/// asks no question in this phase, so open or uncounted consoles refuse.
fn stop_without_consoles(store: &Path, port: u16) -> Result<()> {
    may_stop(confirm::fetch_sessions(store, port))?;
    let stopped = stop::stop_through_owner(store)?;
    tracing::info!(?stopped, "the tray stopped the daemon");
    Ok(())
}

/// `Ok` when a stop closes no console.
fn may_stop(sessions: Sessions) -> Result<()> {
    match sessions {
        Sessions::NoDaemon | Sessions::None => Ok(()),
        Sessions::Open(open) if open.is_empty() => Ok(()),
        Sessions::Open(open) => bail!(
            "the daemon keeps running: {} open console(s) would close; \
             close them, or run `ralphy daemon stop`",
            open.len()
        ),
        Sessions::Unknown => bail!(
            "the daemon keeps running: the open consoles could not be counted; \
             run `ralphy daemon stop`"
        ),
    }
}

#[cfg(test)]
mod tests;
