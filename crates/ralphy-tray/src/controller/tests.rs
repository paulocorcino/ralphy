use std::time::{Duration, Instant};

use super::{Action, Config, Consoles, Controller, Input, Item, MenuState, Shown};

const OPEN_ON_START: Config = Config {
    open_on_start: true,
    has_dialog: true,
    promote: false,
};

const STOP_AND_EXIT: [Action; 3] = [Action::StopDaemon, Action::CloseWindow, Action::Exit];

/// A probe that found no open console.
fn probe(answers: bool) -> Input {
    Input::Probe {
        answers,
        consoles: Consoles::None,
    }
}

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
    tray.step(probe(true), t0);
    tray
}

#[test]
fn on_shows_open_and_quit() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    let actions = tray.step(probe(true), t0);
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
    let first = tray.step(probe(false), t0);
    assert_eq!(starts(&first), 1, "{first:?}");
    let quit_only = MenuState {
        open: false,
        start: false,
        quit: true,
    };
    let actions = tray.step(probe(false), at(t0, 19_900));
    assert_eq!(tray.shown(), Shown::Starting, "{actions:?}");
    assert!(
        first.contains(&Action::Show(Shown::Starting, quit_only)),
        "{first:?}"
    );
    let actions = tray.step(probe(false), at(t0, 20_000));
    assert_eq!(tray.shown(), Shown::Off, "{actions:?}");
}

#[test]
fn off_shows_start_and_quit() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    let actions = tray.step(probe(false), at(t0, 5_000));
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
    tray.step(probe(false), t0);
    let now = at(t0, 1_000);
    assert_eq!(tray.next_poll(now), at(now, 500));
    tray.step(probe(true), now);
    assert_eq!(tray.next_poll(now), at(now, 5_000));
    tray.step(probe(false), at(now, 5_000));
    assert_eq!(tray.next_poll(now), at(now, 5_000));
}

#[test]
fn a_daemon_that_stopped_is_never_restarted() {
    let t0 = Instant::now();
    let mut fresh = Controller::new(OPEN_ON_START);
    assert_eq!(starts(&fresh.step(probe(false), t0)), 1);
    assert_eq!(starts(&fresh.step(probe(false), at(t0, 500))), 0);
    assert_eq!(starts(&fresh.step(probe(false), at(t0, 30_000))), 0);

    let mut tray = on(t0);
    for millis in [5_000, 10_000, 40_000] {
        let actions = tray.step(probe(false), at(t0, millis));
        assert_eq!(starts(&actions), 0, "{actions:?}");
    }
    assert_eq!(tray.shown(), Shown::Off);
}

/// Windows refuses each start while the shutdown is open.
#[test]
fn a_daemon_that_a_shutdown_ended_is_started_until_it_answers() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    let mut started = Vec::new();
    for millis in [5_000, 5_500, 9_500, 10_000, 14_500, 15_000] {
        let now = at(t0, millis);
        let mut actions = tray.step(probe(false), now);
        actions.extend(tray.step(Input::EndedByShutdown, now));
        if starts(&actions) == 1 {
            started.push(millis);
        }
    }
    assert_eq!(started, [5_000, 10_000, 15_000]);
    tray.step(probe(true), at(t0, 15_500));
    assert_eq!(tray.shown(), Shown::On);
}

#[test]
fn the_first_on_opens_the_window_once() {
    let t0 = Instant::now();
    let mut tray = Controller::new(OPEN_ON_START);
    assert_eq!(opens(&tray.step(probe(false), t0)), 0);
    assert_eq!(opens(&tray.step(probe(true), at(t0, 500))), 1);
    assert_eq!(opens(&tray.step(probe(true), at(t0, 5_500))), 0);
    tray.step(probe(false), at(t0, 10_500));
    assert_eq!(tray.shown(), Shown::Off);
    assert_eq!(opens(&tray.step(probe(true), at(t0, 15_500))), 0);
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

    tray.step(probe(false), at(t0, 5_000));
    assert_eq!(tray.shown(), Shown::Off);
    assert_eq!(tray.step(visible, t0), vec![]);
    assert_eq!(tray.step(hidden, t0), vec![]);

    let mut starting = Controller::new(OPEN_ON_START);
    starting.step(probe(false), t0);
    assert_eq!(starting.shown(), Shown::Starting);
    assert_eq!(starting.step(hidden, t0), vec![]);
}

/// A controller whose last probe found the daemon running with `consoles`.
fn on_with(options: Config, consoles: Consoles, t0: Instant) -> Controller {
    let mut tray = Controller::new(options);
    tray.step(
        Input::Probe {
            answers: true,
            consoles,
        },
        t0,
    );
    tray
}

#[test]
fn quit_with_no_console_does_not_ask() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    assert_eq!(tray.step(Input::Menu(Item::Quit), t0), STOP_AND_EXIT);
}

#[test]
fn quit_with_open_consoles_asks_first() {
    let t0 = Instant::now();
    let mut tray = on_with(OPEN_ON_START, Consoles::Open(2), t0);
    assert_eq!(
        tray.step(Input::Menu(Item::Quit), t0),
        vec![Action::AskBeforeStop(Consoles::Open(2))]
    );
    let mut uncounted = on_with(OPEN_ON_START, Consoles::Unknown, t0);
    assert_eq!(
        uncounted.step(Input::Menu(Item::Quit), t0),
        vec![Action::AskBeforeStop(Consoles::Unknown)]
    );
}

#[test]
fn a_no_answer_changes_nothing() {
    let t0 = Instant::now();
    let mut tray = on_with(OPEN_ON_START, Consoles::Open(2), t0);
    tray.step(Input::Menu(Item::Quit), t0);
    assert_eq!(tray.step(Input::Menu(Item::QuitAnswer(false)), t0), vec![]);
    assert_eq!(tray.shown(), Shown::On);
}

#[test]
fn a_yes_answer_stops_closes_and_exits() {
    let t0 = Instant::now();
    let mut tray = on_with(OPEN_ON_START, Consoles::Open(2), t0);
    tray.step(Input::Menu(Item::Quit), t0);
    assert_eq!(
        tray.step(Input::Menu(Item::QuitAnswer(true)), t0),
        STOP_AND_EXIT
    );
}

#[test]
fn without_a_dialog_quit_is_disabled_while_consoles_are_open() {
    let t0 = Instant::now();
    let no_dialog = Config {
        has_dialog: false,
        ..OPEN_ON_START
    };
    let menu = |quit| MenuState {
        open: true,
        start: false,
        quit,
    };
    let mut tray = Controller::new(no_dialog);
    for (consoles, quit) in [
        (Consoles::Open(1), false),
        (Consoles::None, true),
        (Consoles::Unknown, false),
    ] {
        let probe = Input::Probe {
            answers: true,
            consoles,
        };
        let actions = tray.step(probe, t0);
        assert!(
            actions.contains(&Action::Show(Shown::On, menu(quit))),
            "{consoles:?}: {actions:?}"
        );
    }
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
        actions.extend(tray.step(probe(poll > 0), now));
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

#[test]
fn a_changed_binary_starts_the_tray_again_with_no_window() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    assert_eq!(
        tray.step(Input::InstalledChanged, t0),
        vec![Action::RestartFromInstalled, Action::Exit]
    );
}

fn promotes(actions: &[Action]) -> bool {
    actions.contains(&Action::PromoteIcon)
}

#[test]
fn the_promotion_is_retried_until_the_entry_exists() {
    let t0 = Instant::now();
    let mut tray = Controller::new(Config {
        promote: true,
        ..OPEN_ON_START
    });
    assert!(promotes(&tray.step(probe(true), t0)));
    assert!(promotes(&tray.step(probe(true), t0)));
    assert_eq!(tray.step(Input::Promoted, t0), vec![]);
    assert!(!promotes(&tray.step(probe(true), t0)));
    assert!(!promotes(&tray.step(probe(false), t0)));
}

#[test]
fn a_tray_started_again_opens_no_window() {
    let t0 = Instant::now();
    let mut tray = Controller::new(Config {
        open_on_start: false,
        ..OPEN_ON_START
    });
    let actions = tray.step(probe(true), t0);
    assert_eq!(opens(&actions), 0, "{actions:?}");
    assert_eq!(tray.shown(), Shown::On);
}

/// `ralphy open` after `ralphy daemon stop`: the grey tray starts the daemon.
#[test]
fn an_open_request_with_no_daemon_starts_it_and_opens_the_window_once() {
    let t0 = Instant::now();
    let mut tray = on(t0);
    tray.step(probe(false), at(t0, 5_000));
    assert_eq!(tray.shown(), Shown::Off);
    let request = Input::Menu(Item::OpenRequest {
        window_visible: false,
    });
    let asked = tray.step(request, at(t0, 6_000));
    assert_eq!((starts(&asked), opens(&asked)), (1, 0), "{asked:?}");
    let again = tray.step(request, at(t0, 6_100));
    assert_eq!(starts(&again), 0, "one start is under way: {again:?}");
    let up = tray.step(probe(true), at(t0, 7_000));
    assert_eq!(opens(&up), 1, "{up:?}");
    let later = tray.step(probe(true), at(t0, 12_000));
    assert_eq!(opens(&later), 0, "{later:?}");
}

/// A login tray has no state before its first probe, which starts the daemon itself.
#[test]
fn an_open_request_before_the_first_probe_starts_one_daemon() {
    let t0 = Instant::now();
    let mut tray = Controller::new(Config {
        open_on_start: false,
        ..OPEN_ON_START
    });
    let asked = tray.step(
        Input::Menu(Item::OpenRequest {
            window_visible: false,
        }),
        t0,
    );
    assert_eq!(starts(&asked), 0, "{asked:?}");
    assert_eq!(starts(&tray.step(probe(false), at(t0, 10))), 1);
    assert_eq!(opens(&tray.step(probe(true), at(t0, 900))), 1);
}
