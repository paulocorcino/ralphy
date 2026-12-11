use std::time::{Duration, Instant};

use super::{Action, Controller, Input, Item, MenuState, Options, Shown};

const OPEN_ON_START: Options = Options {
    open_on_start: true,
};

fn at(start: Instant, millis: u64) -> Instant {
    start + Duration::from_millis(millis)
}

fn starts(actions: &[Action]) -> usize {
    actions
        .iter()
        .filter(|a| matches!(a, Action::StartDaemon))
        .count()
}

fn opens(actions: &[Action]) -> usize {
    actions
        .iter()
        .filter(|a| matches!(a, Action::OpenWindow))
        .count()
}

/// A controller whose first probe found the daemon running.
fn on(t0: Instant) -> Controller {
    let mut tray = Controller::new(OPEN_ON_START);
    tray.step(Input::Probe(true), t0);
    tray
}

#[test]
fn on_shows_open_and_quit() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    let actions = tray.step(Input::Probe(true), t0);
    let menu = MenuState {
        open: true,
        start: false,
        quit: true,
    };
    assert!(
        actions.contains(&Action::Show(Shown::On, menu)),
        "{actions:?}"
    );
    assert_eq!(tray.shown(), Shown::On);
}

#[test]
fn starting_lasts_at_most_20_seconds() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    let first = tray.step(Input::Probe(false), t0);
    assert_eq!(starts(&first), 1, "{first:?}");
    let quit_only = MenuState {
        open: false,
        start: false,
        quit: true,
    };
    let actions = tray.step(Input::Probe(false), at(t0, 19_900));
    assert_eq!(tray.shown(), Shown::Starting, "{actions:?}");
    assert!(
        first.contains(&Action::Show(Shown::Starting, quit_only)),
        "{first:?}"
    );
    let actions = tray.step(Input::Probe(false), at(t0, 20_000));
    assert_eq!(tray.shown(), Shown::Off, "{actions:?}");
}

#[test]
fn off_shows_start_and_quit() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    let actions = tray.step(Input::Probe(false), at(t0, 5_000));
    let menu = MenuState {
        open: false,
        start: true,
        quit: true,
    };
    assert!(
        actions.contains(&Action::Show(Shown::Off, menu)),
        "{actions:?}"
    );
    assert_eq!(tray.shown(), Shown::Off);
}

#[test]
fn polls_every_500_ms_while_starting_and_5_s_otherwise() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    tray.step(Input::Probe(false), t0);
    let now = at(t0, 1_000);
    assert_eq!(tray.next_poll(now), at(now, 500));
    tray.step(Input::Probe(true), now);
    assert_eq!(tray.next_poll(now), at(now, 5_000));
    tray.step(Input::Probe(false), at(now, 5_000));
    assert_eq!(tray.next_poll(now), at(now, 5_000));
}

#[test]
fn a_daemon_that_stopped_is_never_restarted() {
    let t0 = Instant::now();
    let mut fresh = Controller::new(OPEN_ON_START);
    assert_eq!(starts(&fresh.step(Input::Probe(false), t0)), 1);
    assert_eq!(starts(&fresh.step(Input::Probe(false), at(t0, 500))), 0);
    assert_eq!(starts(&fresh.step(Input::Probe(false), at(t0, 30_000))), 0);

    let mut tray = on(t0);
    for millis in [5_000, 10_000, 40_000] {
        let actions = tray.step(Input::Probe(false), at(t0, millis));
        assert_eq!(starts(&actions), 0, "{actions:?}");
    }
    assert_eq!(tray.shown(), Shown::Off);
}

#[test]
fn the_first_on_opens_the_window_once() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    assert_eq!(opens(&tray.step(Input::Probe(false), t0)), 0);
    assert_eq!(opens(&tray.step(Input::Probe(true), at(t0, 500))), 1);
    assert_eq!(opens(&tray.step(Input::Probe(true), at(t0, 5_500))), 0);
    tray.step(Input::Probe(false), at(t0, 10_500));
    assert_eq!(tray.shown(), Shown::Off);
    assert_eq!(opens(&tray.step(Input::Probe(true), at(t0, 15_500))), 0);
}

#[test]
fn a_click_focuses_an_open_window_or_opens_one() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    let visible = Input::LeftClick {
        window_visible: true,
    };
    let hidden = Input::LeftClick {
        window_visible: false,
    };
    assert_eq!(tray.step(visible, t0), vec![Action::FocusWindow]);
    assert_eq!(tray.step(hidden, t0), vec![Action::OpenWindow]);

    tray.step(Input::Probe(false), at(t0, 5_000));
    assert_eq!(tray.shown(), Shown::Off);
    assert_eq!(tray.step(visible, t0), vec![]);
    assert_eq!(tray.step(hidden, t0), vec![]);

    let mut starting = Controller::new(OPEN_ON_START);
    starting.step(Input::Probe(false), t0);
    assert_eq!(starting.shown(), Shown::Starting);
    assert_eq!(starting.step(hidden, t0), vec![]);
}

#[test]
fn quit_stops_closes_the_window_and_exits() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    assert_eq!(
        tray.step(Input::Menu(Item::Quit), t0),
        vec![Action::StopDaemon, Action::CloseWindow, Action::Exit]
    );
}

#[test]
fn a_refused_stop_keeps_the_tray_and_the_daemon() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    tray.step(Input::Menu(Item::Quit), t0);
    let actions = tray.step(Input::Menu(Item::StopRefused), t0);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, Action::CloseWindow | Action::Exit)),
        "{actions:?}"
    );
    assert_eq!(tray.shown(), Shown::On);
    assert!(
        !actions.iter().any(|a| matches!(a, Action::Show(..))),
        "{actions:?}"
    );
}

#[test]
fn with_no_watcher_the_notice_is_sent_once_and_the_daemon_starts() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    let mut actions = tray.step(Input::Watcher(false), t0);
    for poll in 0..10_u64 {
        let now = at(t0, poll * 500);
        actions.extend(tray.step(Input::Probe(poll > 0), now));
        actions.extend(tray.step(Input::Watcher(false), now));
    }
    let notices = actions
        .iter()
        .filter(|a| matches!(a, Action::NoticeNoIcon))
        .count();
    assert_eq!(notices, 1, "{actions:?}");
    assert_eq!(starts(&actions), 1, "{actions:?}");
    assert_eq!(opens(&actions), 1, "{actions:?}");
}

#[test]
fn with_a_watcher_no_notice_is_sent() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    assert_eq!(tray.step(Input::Watcher(true), t0), vec![]);
}
