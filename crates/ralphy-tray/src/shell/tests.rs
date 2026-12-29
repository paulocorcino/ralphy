use std::cell::{Cell, RefCell};
use std::time::Instant;

use anyhow::{bail, Result};

use super::{
    dispatch, menu_on_left_click, perform, poll, probe, requests, toggle, turn_inputs, After,
    Effects,
};
use crate::controller::{Action, Config, Consoles, Controller, Input, Item, MenuState, Shown};
use crate::installed::Watch;
use crate::session::System;

#[test]
fn a_click_shows_the_menu_on_macos_only() {
    assert!(menu_on_left_click(System::Macos));
    assert!(!menu_on_left_click(System::Windows));
    assert!(!menu_on_left_click(System::Linux));
}

/// Every effect writes its name into `log`; the hooks named in `failing` fail.
fn effects_into<R>(
    log: &RefCell<Vec<&'static str>>,
    failing: &[&str],
    body: impl FnOnce(&mut Effects<'_>) -> R,
) -> R {
    let note = |name| log.borrow_mut().push(name);
    let result = |name| -> Result<()> {
        note(name);
        if failing.contains(&name) {
            bail!("{name} failed");
        }
        Ok(())
    };
    let mut start = || result("start");
    let mut stop = || result("stop");
    let mut ask = |_: Consoles| {
        note("ask");
        false
    };
    let mut open = || result("open");
    let mut close = || result("close");
    let mut toggle_login = || result("login");
    let mut show = |_: Shown, _: MenuState| result("show");
    let mut promote = || {
        note("promote");
        true
    };
    let mut notice = || -> Result<()> {
        note("notice");
        Ok(())
    };
    let mut restart = || result("restart");
    body(&mut Effects {
        start: &mut start,
        stop: &mut stop,
        ask: &mut ask,
        open: &mut open,
        close: &mut close,
        toggle_login: &mut toggle_login,
        show: &mut show,
        notice: &mut notice,
        promote: &mut promote,
        restart: &mut restart,
    })
}

#[test]
fn each_action_reaches_its_hook() {
    let cases = [
        (Action::StartDaemon, After::Next, vec!["start"]),
        (Action::StopDaemon, After::Next, vec!["stop"]),
        (Action::OpenWindow, After::Next, vec!["open"]),
        (Action::ToggleLogin, After::Next, vec!["login"]),
        (Action::NoticeNoIcon, After::Next, vec!["notice"]),
        (
            Action::AskBeforeStop(Consoles::Open(2)),
            After::Feed(Input::Menu(Item::QuitAnswer(false))),
            vec!["ask"],
        ),
        (
            Action::PromoteIcon,
            After::Feed(Input::Promoted),
            vec!["promote"],
        ),
        (Action::RestartFromInstalled, After::Next, vec!["restart"]),
        (Action::Exit, After::Exit, vec![]),
    ];
    for (action, after, effects) in cases {
        let log = RefCell::new(Vec::new());
        let got = effects_into(&log, &[], |fx| dispatch(action, fx));
        assert_eq!(got, after, "{action:?}");
        assert_eq!(*log.borrow(), effects, "{action:?}");
    }
    for (action, hook, fed) in [
        (Action::StopDaemon, "stop", Item::StopRefused),
        (Action::RestartFromInstalled, "restart", Item::RestartFailed),
    ] {
        let log = RefCell::new(Vec::new());
        let failed = effects_into(&log, &[hook], |fx| dispatch(action, fx));
        assert_eq!(failed, After::Feed(Input::Menu(fed)), "{action:?}");
        assert_eq!(*log.borrow(), [hook], "{action:?}");
    }
}

const QUIET: Config = Config {
    open_on_start: false,
    has_dialog: true,
    promote: false,
};

#[test]
fn a_refused_stop_keeps_the_window_and_the_tray() {
    let mut controller = Controller::new(QUIET);
    let quit = vec![Action::StopDaemon, Action::CloseWindow, Action::Exit];
    let log = RefCell::new(Vec::new());
    let exits = effects_into(&log, &["stop"], |fx| {
        perform(&mut controller, quit, fx, Instant::now())
    });
    assert!(!exits);
    assert_eq!(*log.borrow(), ["stop"]);
}

#[test]
fn a_failed_restart_keeps_the_tray() {
    let mut controller = Controller::new(QUIET);
    let restart = controller.step(Input::InstalledChanged, Instant::now());
    let log = RefCell::new(Vec::new());
    let exits = effects_into(&log, &["restart"], |fx| {
        perform(&mut controller, restart, fx, Instant::now())
    });
    assert!(!exits, "the tray runs on");
    assert_eq!(*log.borrow(), ["restart"]);
}

/// The check mark can be old: another command may have changed the entry.
#[test]
fn start_at_login_changes_what_is_on_disk() {
    for on_disk in [true, false] {
        let set = Cell::new(None);
        let mut write = |on| {
            set.set(Some(on));
            Ok(())
        };
        toggle(&mut || Ok(on_disk), &mut write).expect("the change");
        assert_eq!(set.get(), Some(!on_disk));
        set.set(None);
        let mut write = |on| {
            set.set(Some(on));
            Ok(())
        };
        toggle(&mut || bail!("no folder"), &mut write).expect_err("an unknown state");
        assert_eq!(set.get(), None, "an unknown state is not changed");
    }
    let mut controller = Controller::new(QUIET);
    let chosen = controller.step(Input::Menu(Item::ToggleLogin), Instant::now());
    assert_eq!(chosen, [Action::ToggleLogin]);
}

/// The uninstall stops the daemon itself, and asks nothing about the consoles.
#[test]
fn an_exit_request_closes_the_window_and_ends_the_tray() {
    use crate::single::{acquire, request_exit, Acquired};

    let store = tempfile::tempdir().expect("a temp store");
    let Acquired::First(guard) = acquire(store.path()).expect("the lock") else {
        panic!("the only tray of a new store");
    };
    assert_eq!(requests(&guard), []);
    request_exit(store.path()).expect("the request");
    let asked = requests(&guard);
    assert_eq!(asked, [Input::ExitRequested]);

    let mut controller = Controller::new(QUIET);
    let actions = controller.step(asked[0], Instant::now());
    let log = RefCell::new(Vec::new());
    let exits = effects_into(&log, &[], |fx| {
        perform(&mut controller, actions, fx, Instant::now())
    });
    assert!(exits);
    assert_eq!(*log.borrow(), ["close"]);
}

const QUIT: Input = Input::Menu(Item::Quit);
const FRESH: Input = Input::Probe {
    answers: true,
    consoles: Consoles::Open(3),
};

#[test]
fn quit_counts_the_consoles_again_first() {
    let (inputs, polled) = turn_inputs(vec![QUIT], false, || vec![FRESH]);
    assert_eq!(inputs, [FRESH, QUIT]);
    assert!(polled);
}

#[test]
fn a_turn_polls_only_when_due() {
    let start = Input::Menu(Item::Start);
    let (inputs, polled) = turn_inputs(vec![start], false, || panic!("no poll is due"));
    assert_eq!(inputs, [start]);
    assert!(!polled);
    let (inputs, polled) = turn_inputs(vec![start], true, || vec![FRESH]);
    assert_eq!(inputs, [FRESH, start]);
    assert!(polled);
}

#[test]
fn the_probe_reads_the_consoles_only_when_the_daemon_answers() {
    let read = Cell::new(0);
    let mut consoles = || {
        read.set(read.get() + 1);
        Consoles::Open(2)
    };
    let answered = probe(&mut || true, &mut consoles);
    let open = Input::Probe {
        answers: true,
        consoles: Consoles::Open(2),
    };
    assert_eq!(answered, open);
    let silent = probe(&mut || false, &mut consoles);
    let none = Input::Probe {
        answers: false,
        consoles: Consoles::None,
    };
    assert_eq!(silent, none);
    assert_eq!(
        read.get(),
        1,
        "a silent daemon is not asked for its consoles"
    );
}

#[cfg(windows)]
#[test]
fn the_promotion_settles_unless_the_entry_is_missing() {
    use super::settled;
    use crate::promote::Promotion;

    assert!(!settled(Ok(Promotion::NoEntry)));
    assert!(settled(Ok(Promotion::Promoted)));
    assert!(settled(Ok(Promotion::AlreadySet(0))));
    assert!(settled(Err(anyhow::anyhow!("the registry refused"))));
}

#[test]
fn only_a_silent_daemon_was_ended_by_a_shutdown() {
    let folder = tempfile::tempdir().expect("a temp dir");
    let watch = Watch::new(folder.path().join("ralphy"));
    let silent = probe(&mut || false, &mut || Consoles::None);
    let ended = poll(silent, &mut || true, &watch);
    assert_eq!(ended, [silent, Input::EndedByShutdown]);
    assert_eq!(poll(silent, &mut || false, &watch), [silent]);
    assert_eq!(poll(FRESH, &mut || true, &watch), [FRESH]);
}
