use std::cell::RefCell;
use std::time::Instant;

use anyhow::{bail, Result};

use super::{dispatch, perform, After, Effects};
use crate::controller::{Action, Consoles, Controller, Input, Item, MenuState, Options, Shown};

/// Every effect writes its name into `log`; the stop hook fails when `refuse_stop` is set.
fn effects_into<R>(
    log: &RefCell<Vec<&'static str>>,
    refuse_stop: bool,
    body: impl FnOnce(&mut Effects<'_>) -> R,
) -> R {
    let note = |name| log.borrow_mut().push(name);
    let mut start = || -> Result<()> {
        note("start");
        Ok(())
    };
    let mut stop = || -> Result<()> {
        note("stop");
        if refuse_stop {
            bail!("consoles are open");
        }
        Ok(())
    };
    let mut ask = |_: Consoles| {
        note("ask");
        false
    };
    let mut open = || -> Result<()> {
        note("open");
        Ok(())
    };
    let mut close = || -> Result<()> {
        note("close");
        Ok(())
    };
    let mut show = |_: Shown, _: MenuState| -> Result<()> {
        note("show");
        Ok(())
    };
    let mut promote = || {
        note("promote");
        true
    };
    let mut restart = || -> Result<()> {
        note("restart");
        Ok(())
    };
    body(&mut Effects {
        start: &mut start,
        stop: &mut stop,
        ask: &mut ask,
        open: &mut open,
        close: &mut close,
        show: &mut show,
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
        let got = effects_into(&log, false, |fx| dispatch(action, fx));
        assert_eq!(got, after, "{action:?}");
        assert_eq!(*log.borrow(), effects, "{action:?}");
    }
    let log = RefCell::new(Vec::new());
    let refused = effects_into(&log, true, |fx| dispatch(Action::StopDaemon, fx));
    assert_eq!(refused, After::Feed(Input::Menu(Item::StopRefused)));
    assert_eq!(*log.borrow(), ["stop"]);
}

#[test]
fn a_refused_stop_keeps_the_window_and_the_tray() {
    let mut controller = Controller::new(Options {
        open_on_start: false,
        has_dialog: true,
        promote: false,
    });
    let quit = vec![Action::StopDaemon, Action::CloseWindow, Action::Exit];
    let log = RefCell::new(Vec::new());
    let exits = effects_into(&log, true, |fx| {
        perform(&mut controller, quit, fx, Instant::now())
    });
    assert!(!exits);
    assert_eq!(*log.borrow(), ["stop"]);
}
