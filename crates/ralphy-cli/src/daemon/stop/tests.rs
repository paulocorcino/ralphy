use std::cell::RefCell;

use super::*;

const NO_AGENT: LaunchdAgent = LaunchdAgent::NotLoaded;

/// The commands `stop_by` ran and the kills it made, with a uid of 501.
struct Recorder {
    commands: RefCell<Vec<Vec<String>>>,
    kills: RefCell<u32>,
}

impl Recorder {
    fn new() -> Self {
        Self {
            commands: RefCell::new(Vec::new()),
            kills: RefCell::new(0),
        }
    }

    fn stop(&self, route: Route, recorded_ran: bool) -> Stopped {
        let run = |argv: &[String]| {
            self.commands.borrow_mut().push(argv.to_vec());
            Ok(())
        };
        let kill = || {
            *self.kills.borrow_mut() += 1;
            Ok(recorded_ran)
        };
        stop_by(
            route,
            &Effects {
                run: &run,
                uid: &|| Ok("501".to_owned()),
                wait_for_unload: &|| run(&["wait for the unload".to_owned()]),
                kill_recorded: &kill,
            },
        )
        .expect("the stop succeeds")
    }
}

#[test]
fn a_daemon_under_the_systemd_unit_is_stopped_through_systemctl() {
    assert_eq!(
        route(Some(4242), Some(4242), NO_AGENT, true),
        Route::Systemd
    );
    assert_eq!(
        route(Some(4242), Some(17), NO_AGENT, true),
        Route::RecordedPid
    );
    assert_eq!(route(Some(4242), None, NO_AGENT, true), Route::RecordedPid);
    assert_eq!(route(None, None, NO_AGENT, true), Route::RecordedPid);
}

#[test]
fn a_daemon_under_the_launchd_agent_is_stopped_through_bootout() {
    let running = |pid| LaunchdAgent::Loaded { pid: Some(pid) };
    assert_eq!(route(Some(3136), None, running(3136), true), Route::Launchd);
    assert_eq!(route(None, None, running(3307), true), Route::Launchd);
    assert_eq!(
        route(Some(3061), None, running(3136), true),
        Route::RecordedPidThenLaunchd
    );
    assert_eq!(
        route(None, None, LaunchdAgent::Loaded { pid: None }, true),
        Route::RecordedPid
    );
}

#[test]
fn a_scratch_store_does_not_boot_out_the_agent() {
    let running = LaunchdAgent::Loaded { pid: Some(3307) };
    assert_eq!(route(None, None, running, false), Route::RecordedPid);
    let other = LaunchdAgent::Loaded { pid: Some(3136) };
    assert_eq!(route(Some(3061), None, other, false), Route::RecordedPid);
}

#[test]
fn the_managed_routes_never_kill_the_pid() {
    let never_kill =
        || -> Result<bool> { panic!("a managed daemon must not be killed by its pid") };
    for (route, owner) in [(Route::Systemd, UNIT_NAME), (Route::Launchd, LAUNCHD_LABEL)] {
        let ran = RefCell::new(0);
        let run = |_: &[String]| {
            *ran.borrow_mut() += 1;
            Ok(())
        };
        let stopped = stop_by(
            route,
            &Effects {
                run: &run,
                uid: &|| Ok("501".to_owned()),
                wait_for_unload: &|| Ok(()),
                kill_recorded: &never_kill,
            },
        )
        .expect("the stop succeeds");
        assert_eq!(stopped, Stopped::Manager(owner));
        assert_eq!(*ran.borrow(), 1, "{route:?} runs its manager once");
    }
}

#[test]
fn the_manager_commands_name_the_unit_and_the_agent() {
    assert_eq!(
        systemd_stop_argv(),
        ["systemctl", "--user", "stop", "ralphy-daemon.service"]
    );
    assert_eq!(
        bootout_argv("501"),
        ["launchctl", "bootout", "gui/501/dev.ralphy.daemon"]
    );
}

#[test]
fn a_daemon_outside_the_agent_is_killed_and_the_agent_stopped() {
    let recorder = Recorder::new();
    let stopped = recorder.stop(Route::RecordedPidThenLaunchd, true);
    assert_eq!(stopped, Stopped::Manager(LAUNCHD_LABEL));
    assert_eq!(*recorder.kills.borrow(), 1);
    let unloaded = vec!["wait for the unload".to_owned()];
    assert_eq!(*recorder.commands.borrow(), [bootout_argv("501"), unloaded]);
}

#[test]
fn a_no_to_the_question_stops_nothing() {
    let stopped = stop_after_question(
        || Ok(false),
        || -> Result<Stopped> { panic!("the stop must not run after a no") },
    )
    .expect("a no is not an error");
    assert_eq!(stopped, None);
    let stopped = stop_after_question(|| Ok(true), || Ok(Stopped::Pid)).expect("a yes stops");
    assert_eq!(stopped, Some(Stopped::Pid));
}
