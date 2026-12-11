//! The tray controller: a state machine with no I/O. It turns probe results,
//! clicks, menu items and the clock into the state shown, the menu and the
//! actions the native shell runs (ADR-0097 D3–D7).

use std::time::{Duration, Instant};

/// The poll period while a start the tray asked for is under way.
const POLL_STARTING: Duration = Duration::from_millis(500);
/// The poll period otherwise (ADR-0097 D4).
const POLL: Duration = Duration::from_secs(5);
/// How long the tray shows a start it asked for before it shows off.
const STARTING_FOR: Duration = Duration::from_secs(20);

/// The daemon state the icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    On,
    Starting,
    Off,
}

impl Shown {
    /// The menu items enabled in this state.
    pub(crate) fn menu(self) -> MenuState {
        MenuState {
            open: self == Shown::On,
            start: self == Shown::Off,
            quit: true,
        }
    }
}

/// Which menu items are enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MenuState {
    pub open: bool,
    pub start: bool,
    pub quit: bool,
}

/// A menu item the person chose, or the answer of a hook the shell ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Open {
        window_visible: bool,
    },
    Start,
    Quit,
    /// The start hook failed.
    StartFailed,
    /// The stop hook refused: the daemon and the tray keep running.
    StopRefused,
    /// A second `ralphy tray` asked this one to open the window.
    OpenRequest {
        window_visible: bool,
    },
}

/// What the shell feeds the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    /// The answer of the `daemon status` probe: whether the daemon answers.
    Probe(bool),
    LeftClick {
        window_visible: bool,
    },
    Menu(Item),
    /// Whether a `StatusNotifierWatcher` runs, asked once at start: with none,
    /// no tray icon can show (ADR-0097 D9).
    Watcher(bool),
}

/// What the controller asks the shell to do, in order. When `StopDaemon`
/// fails, the shell feeds `Item::StopRefused` back and drops the actions
/// that follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    StartDaemon,
    StopDaemon,
    OpenWindow,
    FocusWindow,
    CloseWindow,
    Exit,
    Show(Shown, MenuState),
    /// Tell the person, once, that this desktop shows no tray icon.
    NoticeNoIcon,
}

/// The choices the composition root makes for the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The first time the daemon answers, open the window.
    pub open_on_start: bool,
}

/// The tray's state between inputs.
#[derive(Debug)]
pub(crate) struct Controller {
    options: Options,
    shown: Option<Shown>,
    /// When the start the tray asked for began, while it lasts.
    starting_since: Option<Instant>,
    probed: bool,
    window_opened: bool,
    noticed: bool,
}

impl Controller {
    pub(crate) fn new(options: Options) -> Self {
        Self {
            options,
            shown: None,
            starting_since: None,
            probed: false,
            window_opened: false,
            noticed: false,
        }
    }

    /// The state the icon shows; off until the first probe.
    pub(crate) fn shown(&self) -> Shown {
        self.shown.unwrap_or(Shown::Off)
    }

    /// When the shell probes the daemon next.
    pub(crate) fn next_poll(&self, now: Instant) -> Instant {
        if self.shown() == Shown::Starting {
            now + POLL_STARTING
        } else {
            now + POLL
        }
    }

    /// Take one input at `now` and return the actions to run, in order.
    pub(crate) fn step(&mut self, input: Input, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        match input {
            Input::Probe(answers) => self.probe(answers, now, &mut actions),
            Input::LeftClick { window_visible } => self.open(window_visible, &mut actions),
            Input::Menu(item) => self.menu(item, now, &mut actions),
            Input::Watcher(online) => self.watcher(online, &mut actions),
        }
        actions
    }

    fn probe(&mut self, answers: bool, now: Instant, actions: &mut Vec<Action>) {
        let first = !self.probed;
        self.probed = true;
        if answers {
            self.starting_since = None;
            self.show(Shown::On, actions);
            self.open_on_first_on(actions);
        } else if first {
            // ADR-0097 D3 and D5: only the first probe starts a daemon on its own.
            self.start(now, actions);
        } else if self
            .starting_since
            .is_some_and(|since| now.saturating_duration_since(since) < STARTING_FOR)
        {
            self.show(Shown::Starting, actions);
        } else {
            self.starting_since = None;
            self.show(Shown::Off, actions);
        }
    }

    fn watcher(&mut self, online: bool, actions: &mut Vec<Action>) {
        if !online && !self.noticed {
            self.noticed = true;
            actions.push(Action::NoticeNoIcon);
        }
    }

    fn menu(&mut self, item: Item, now: Instant, actions: &mut Vec<Action>) {
        match item {
            Item::Open { window_visible } | Item::OpenRequest { window_visible } => {
                self.open(window_visible, actions);
            }
            Item::Start => {
                if self.shown() == Shown::Off {
                    self.start(now, actions);
                }
            }
            Item::Quit => {
                actions.extend([Action::StopDaemon, Action::CloseWindow, Action::Exit]);
            }
            Item::StartFailed => {
                self.starting_since = None;
                self.show(Shown::Off, actions);
            }
            Item::StopRefused => {}
        }
    }

    fn start(&mut self, now: Instant, actions: &mut Vec<Action>) {
        actions.push(Action::StartDaemon);
        self.starting_since = Some(now);
        self.show(Shown::Starting, actions);
    }

    /// Open the window, or bring the open one to the front, while the daemon runs.
    fn open(&mut self, window_visible: bool, actions: &mut Vec<Action>) {
        if self.shown() != Shown::On {
            return;
        }
        if window_visible {
            actions.push(Action::FocusWindow);
        } else {
            self.window_opened = true;
            actions.push(Action::OpenWindow);
        }
    }

    fn open_on_first_on(&mut self, actions: &mut Vec<Action>) {
        if self.options.open_on_start && !self.window_opened {
            self.window_opened = true;
            actions.push(Action::OpenWindow);
        }
    }

    fn show(&mut self, shown: Shown, actions: &mut Vec<Action>) {
        if self.shown != Some(shown) {
            self.shown = Some(shown);
            actions.push(Action::Show(shown, shown.menu()));
        }
    }
}

#[cfg(test)]
mod tests;
