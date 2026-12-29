//! Start the daemon of this account through the service manager that owns it.
//!
//! When autostart wrote a systemd user unit or a launchd agent, the daemon is
//! started through that manager. A detached daemon next to a managed one makes
//! two daemons fight for one port: the manager starts its own at the next
//! logon, and launchd's `KeepAlive` retries every ten seconds (measured in
//! `restart/service.rs`). Only with no entry is a detached daemon started.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ralphy_daemon::autostart::{self, LAUNCHD_LABEL, UNIT_NAME};

use super::restart::service::{self, LaunchdAgent};
use super::restart::{effective, spawn_detached};

/// The system this program runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    Windows,
    Linux,
    MacOs,
}

impl System {
    fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// The autostart entries of this account, and whether the store to start is
/// the one they run.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entries {
    unit_file: bool,
    agent_plist: Option<PathBuf>,
    managed_store: bool,
}

impl Entries {
    /// The entries `autostart` wrote under `home`.
    fn under(home: &Path, managed_store: bool) -> Self {
        let plist = autostart::launch_agent_path_in(home);
        Self {
            unit_file: autostart::unit_path_in(home).is_file(),
            agent_plist: plist.is_file().then_some(plist),
            managed_store,
        }
    }
}

/// Who starts the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StartRoute {
    /// `systemctl --user start` the unit.
    Systemd,
    /// The agent is loaded: `launchctl kickstart` it.
    LaunchdKickstart,
    /// The agent is not loaded: `launchctl bootstrap` its plist, which starts
    /// the daemon at once (`RunAtLoad`).
    LaunchdBootstrap(PathBuf),
    /// No manager owns the daemon: spawn it detached.
    Detached,
}

/// The route for `system` with `entries`, and the agent as launchd reports it.
fn start_route(system: System, entries: &Entries, agent: LaunchdAgent) -> StartRoute {
    if !entries.managed_store {
        return StartRoute::Detached;
    }
    match system {
        System::Linux if entries.unit_file => StartRoute::Systemd,
        System::MacOs => launchd_route(entries.agent_plist.as_ref(), agent),
        System::Windows | System::Linux => StartRoute::Detached,
    }
}

fn launchd_route(plist: Option<&PathBuf>, agent: LaunchdAgent) -> StartRoute {
    match (plist, agent) {
        (_, LaunchdAgent::Loaded { .. }) => StartRoute::LaunchdKickstart,
        (Some(plist), LaunchdAgent::NotLoaded) => StartRoute::LaunchdBootstrap(plist.clone()),
        (None, LaunchdAgent::NotLoaded) => StartRoute::Detached,
    }
}

/// The effects of a start, given as closures so a test runs no manager and
/// spawns no daemon.
struct Effects<'a> {
    /// Run a manager command, given as its program and arguments.
    run: &'a dyn Fn(&[String]) -> Result<()>,
    /// The uid of the `gui/<uid>` launchd domain of this account.
    uid: &'a dyn Fn() -> Result<String>,
    /// Spawn a detached daemon.
    spawn: &'a dyn Fn() -> Result<()>,
}

fn start_by(route: &StartRoute, fx: &Effects<'_>) -> Result<()> {
    match route {
        StartRoute::Systemd => (fx.run)(&systemd_start_argv()),
        StartRoute::LaunchdKickstart => (fx.run)(&kickstart_argv(&(fx.uid)()?)),
        StartRoute::LaunchdBootstrap(plist) => (fx.run)(&bootstrap_argv(&(fx.uid)()?, plist)),
        StartRoute::Detached => (fx.spawn)(),
    }
}

fn systemd_start_argv() -> Vec<String> {
    ["systemctl", "--user", "start", UNIT_NAME]
        .map(str::to_owned)
        .to_vec()
}

/// Without `-k`: a running agent is left as it is.
fn kickstart_argv(uid: &str) -> Vec<String> {
    vec![
        "launchctl".to_owned(),
        "kickstart".to_owned(),
        format!("gui/{uid}/{LAUNCHD_LABEL}"),
    ]
}

fn bootstrap_argv(uid: &str, plist: &Path) -> Vec<String> {
    vec![
        "launchctl".to_owned(),
        "bootstrap".to_owned(),
        format!("gui/{uid}"),
        plist.display().to_string(),
    ]
}

/// Start the daemon of `store` through the systemd unit or the launchd agent
/// when one exists, else detached from `installed` with the arguments the last
/// daemon was started with.
pub(crate) fn start_through_owner(installed: &Path, store: &Path) -> Result<()> {
    start_by_owner(store, &|| {
        let args = effective(&ralphy_daemon::pidfile::read_args_in(store));
        spawn_detached(installed, &args, store).map(drop)
    })
}

/// Start the daemon of `store` through the systemd unit or the launchd agent when one exists,
/// else with `spawn`.
pub(super) fn start_by_owner(store: &Path, spawn: &dyn Fn() -> Result<()>) -> Result<()> {
    let home = ralphy_proc_util::home_dir().context("could not resolve the home directory")?;
    let entries = Entries::under(&home, service::is_managed_store(store));
    let route = start_route(System::current(), &entries, service::launchd_agent());
    tracing::info!(?route, "starting the daemon");
    start_by(
        &route,
        &Effects {
            run: &service::run_command,
            uid: &service::current_uid,
            spawn,
        },
    )
}

#[cfg(test)]
mod tests;
