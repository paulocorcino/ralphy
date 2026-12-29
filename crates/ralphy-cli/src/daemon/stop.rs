//! `ralphy daemon stop`: end the daemon of this account through its owner.
//!
//! A daemon that a systemd user unit or a launchd agent runs is stopped through
//! that manager: a killed pid looks like a crash to `Restart=on-failure` and
//! `KeepAlive`, and the manager starts the daemon again (ADR-0097 D14). Only a
//! daemon no manager owns is ended by its recorded pid, through
//! `restart::stop`, which proves the pid is the daemon first, then asks it to
//! stop cleanly and kills it only when it has not exited 10 s later.

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_daemon::autostart::{LAUNCHD_LABEL, UNIT_NAME};

use super::restart::service::{self, LaunchdAgent, LaunchdPlan};

/// How long a daemon asked to stop has to save its consoles' screens and exit
/// before it is killed (ADR-0083 D6).
pub(super) const CLEAN_STOP_WAIT: Duration = Duration::from_secs(10);
/// How long the daemon has to accept the stop request.
const ASK_TIMEOUT: Duration = Duration::from_secs(3);
/// How often a clean stop checks whether the daemon exited.
const POLL: Duration = Duration::from_millis(100);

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
    wait_for_unload: &'a dyn Fn() -> Result<()>,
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
    (fx.wait_for_unload)()?;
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

/// Stop the daemon of `store` through the systemd unit, the launchd agent or
/// its recorded pid, whichever owns it. Asks nothing.
pub(crate) fn stop_through_owner(store: &Path) -> Result<Stopped> {
    let recorded = ralphy_daemon::pidfile::read_in(store);
    let route = route(
        recorded,
        service::systemd_main_pid(),
        service::launchd_agent(),
        service::is_managed_store(store),
    );
    if route == Route::Systemd {
        service::refresh_unit();
    }
    stop_by(
        route,
        &Effects {
            run: &service::run_command,
            uid: &service::current_uid,
            wait_for_unload: &service::wait_for_unload,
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

/// Ask the daemon to stop; kill `pid` only when it did not accept, or did
/// not exit within `wait`.
pub(super) fn ask_then_kill(
    pid: u32,
    ask: impl FnOnce() -> bool,
    alive: impl Fn(u32) -> bool,
    wait: Duration,
    kill: impl FnOnce(u32),
) {
    let exited = ask() && super::restart::started(|| !alive(pid), wait, POLL);
    if !exited {
        kill(pid);
    }
}

/// `POST /api/daemon/stop` on the daemon at `address`; whether it accepted.
pub(super) fn ask_clean_stop(address: SocketAddr) -> bool {
    match post_clean_stop(address) {
        Ok(accepted) => accepted,
        Err(e) => {
            tracing::debug!(error = %format!("{e:#}"), "the daemon did not accept the stop");
            false
        }
    }
}

fn post_clean_stop(address: SocketAddr) -> Result<bool> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(ASK_TIMEOUT))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let url = format!("http://{address}/api/daemon/stop");
    let (resp, bearer) = super::bearer::ask(|bearer| {
        let sent = bearer.on(agent.post(&url)).send_empty();
        sent.context("asking the daemon to stop")
    })?;
    match resp.status().as_u16() {
        202 => Ok(true),
        status => Err(bearer.refused(status)),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod clean_stop_tests {
    use std::cell::RefCell;
    use std::time::Instant;

    use super::*;

    const WAIT: Duration = Duration::from_millis(300);

    /// The steps `ask_then_kill` took, for a daemon that exits after `exits_after`.
    fn steps(accepts: bool, exits_after: Option<Duration>) -> (Vec<&'static str>, Duration) {
        let steps = RefCell::new(Vec::new());
        let asked = RefCell::new(None);
        let alive = |_| match (*asked.borrow(), exits_after) {
            (Some(at), Some(after)) => Instant::now().duration_since(at) < after,
            _ => true,
        };
        let begin = Instant::now();
        ask_then_kill(
            7,
            || {
                steps.borrow_mut().push("ask");
                *asked.borrow_mut() = accepts.then(Instant::now);
                accepts
            },
            alive,
            WAIT,
            |_| steps.borrow_mut().push("kill"),
        );
        (steps.into_inner(), begin.elapsed())
    }

    #[test]
    fn stop_asks_the_daemon_before_it_kills() {
        assert_eq!(CLEAN_STOP_WAIT, Duration::from_secs(10));
        let (clean, _) = steps(true, Some(Duration::from_millis(50)));
        assert_eq!(
            clean,
            ["ask"],
            "a daemon that exits when asked is not killed"
        );
        let (stuck, took) = steps(true, None);
        assert_eq!(stuck, ["ask", "kill"]);
        assert!(
            took >= WAIT,
            "the kill came before the wait ended: {took:?}"
        );
        let (refused, _) = steps(false, None);
        assert_eq!(refused, ["ask", "kill"], "a daemon that refuses is killed");
    }
}
