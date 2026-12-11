//! `ralphy daemon stop`: end the daemon of this account through its owner.
//!
//! A daemon that a systemd user unit or a launchd agent runs is stopped through
//! that manager: a killed pid looks like a crash to `Restart=on-failure` and
//! `KeepAlive`, and the manager starts the daemon again (ADR-0097 D14). Only a
//! daemon no manager owns is ended by its recorded pid, through
//! `restart::stop`, which proves the pid is the daemon first.

use std::path::Path;

use anyhow::{bail, Context, Result};
use ralphy_daemon::autostart::{LAUNCHD_LABEL, UNIT_NAME};

use super::restart::service::{self, LaunchdAgent, LaunchdPlan};

/// Who ends the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// The recorded pid is the main process of the systemd user unit.
    Systemd,
    /// The launchd agent runs the daemon.
    Launchd,
    /// No manager owns the daemon: end the recorded pid.
    RecordedPid,
    /// The agent is loaded, but the recorded daemon runs outside it: end that
    /// daemon, then stop the agent so it does not start another one.
    RecordedPidThenLaunchd,
}

/// What a stop did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stopped {
    /// The named unit or agent stopped the daemon.
    Manager(&'static str),
    /// The recorded pid was ended.
    Pid,
    /// No daemon was running.
    NoDaemon,
}

/// The effects of a stop, given as closures so a test runs no manager and
/// kills no process.
struct Effects<'a> {
    /// Run a manager command, given as its program and arguments.
    run: &'a dyn Fn(&[String]) -> Result<()>,
    /// The uid of the `gui/<uid>` launchd domain of this account.
    uid: &'a dyn Fn() -> Result<String>,
    /// End the recorded daemon; whether one was running.
    kill_recorded: &'a dyn Fn() -> Result<bool>,
}

/// The agent runs the default store: its plist sets no `RALPHY_DAEMON_DIR`.
/// A stop of any other store takes no launchd route.
fn route(
    recorded: Option<u32>,
    unit_main_pid: Option<u32>,
    agent: LaunchdAgent,
    agent_store: bool,
) -> Route {
    if recorded.is_some() && recorded == unit_main_pid {
        return Route::Systemd;
    }
    if !agent_store {
        return Route::RecordedPid;
    }
    match service::launchd_plan(recorded, agent) {
        LaunchdPlan::NotTheAgent => Route::RecordedPid,
        LaunchdPlan::Kickstart => Route::Launchd,
        LaunchdPlan::StopThenKickstart => Route::RecordedPidThenLaunchd,
    }
}

fn stop_by(route: Route, fx: &Effects<'_>) -> Result<Stopped> {
    match route {
        Route::Systemd => {
            (fx.run)(&systemd_stop_argv())?;
            Ok(Stopped::Manager(UNIT_NAME))
        }
        Route::Launchd => bootout(fx),
        Route::RecordedPidThenLaunchd => {
            (fx.kill_recorded)()?;
            bootout(fx)
        }
        Route::RecordedPid => Ok(if (fx.kill_recorded)()? {
            Stopped::Pid
        } else {
            Stopped::NoDaemon
        }),
    }
}

fn bootout(fx: &Effects<'_>) -> Result<Stopped> {
    (fx.run)(&bootout_argv(&(fx.uid)()?))?;
    Ok(Stopped::Manager(LAUNCHD_LABEL))
}

fn systemd_stop_argv() -> Vec<String> {
    ["systemctl", "--user", "stop", UNIT_NAME]
        .map(str::to_owned)
        .to_vec()
}

/// `launchctl bootout` unloads the agent, so `KeepAlive` starts nothing.
fn bootout_argv(uid: &str) -> Vec<String> {
    vec![
        "launchctl".to_owned(),
        "bootout".to_owned(),
        format!("gui/{uid}/{LAUNCHD_LABEL}"),
    ]
}

fn run_command(command: &[String]) -> Result<()> {
    let Some((program, arguments)) = command.split_first() else {
        bail!("no command to run");
    };
    let status = std::process::Command::new(program)
        .args(arguments)
        .status()
        .with_context(|| format!("running {}", command.join(" ")))?;
    if !status.success() {
        bail!("{} failed ({status})", command.join(" "));
    }
    Ok(())
}

/// Stop the daemon of `store` through the systemd unit, the launchd agent or
/// its recorded pid, whichever owns it. Asks nothing.
pub(crate) fn stop_through_owner(store: &Path) -> Result<Stopped> {
    let recorded = ralphy_daemon::pidfile::read_in(store);
    let agent_store = ralphy_daemon::auth::os_default_store()
        .is_some_and(|default| ralphy_daemon::auth::same_dir(store, &default));
    let route = route(
        recorded,
        service::systemd_main_pid(),
        service::launchd_agent(),
        agent_store,
    );
    stop_by(
        route,
        &Effects {
            run: &run_command,
            uid: &service::current_uid,
            kill_recorded: &|| super::restart::stop(store),
        },
    )
}

/// `stop` only when `confirm` agrees; `None` when it did not.
fn stop_after_question(
    confirm: impl FnOnce() -> Result<bool>,
    stop: impl FnOnce() -> Result<Stopped>,
) -> Result<Option<Stopped>> {
    if !confirm()? {
        return Ok(None);
    }
    stop().map(Some)
}

fn report(stopped: Stopped) -> String {
    match stopped {
        Stopped::Manager(owner) => format!("stopped the daemon through {owner}"),
        Stopped::Pid => "stopped the daemon".to_owned(),
        Stopped::NoDaemon => "no daemon was running".to_owned(),
    }
}

/// `ralphy daemon stop`: ask before open consoles close, then stop the daemon.
pub(crate) fn run(yes: bool) -> Result<()> {
    let store = ralphy_daemon::auth::store_dir()?;
    let port = super::locate::daemon_port(&store);
    let stopped = stop_after_question(
        || super::confirm::confirm_with_daemon(&store, port, yes),
        || stop_through_owner(&store),
    )?;
    if let Some(stopped) = stopped {
        outln!("{}", report(stopped));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
