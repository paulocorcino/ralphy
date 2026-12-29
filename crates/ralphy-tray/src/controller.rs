//! The tray controller: a state machine with no I/O. It turns probe results,
//! clicks, menu items and the clock into the state shown, the menu and the
//! actions the native shell runs (ADR-0097 D3–D7).

use std::time::{Duration, Instant};

/// The poll period while a start the tray asked for is under way.
const POLL_STARTING: Duration = Duration::from_millis(500);
/// The poll period otherwise (ADR-0097 D4).
const POLL: Duration = Duration::from_secs(5);
/// How long one start gets while Windows may still refuse it (ADR-0097 D5).
const START_AGAIN: Duration = Duration::from_secs(5);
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
    /// Turn the start at login on or off.
    ToggleLogin,
    Quit,
    /// The start hook failed.
    StartFailed,
    /// The stop hook refused: the daemon and the tray keep running.
    StopRefused,
    /// The answer to the question Quit asked: true goes on with Quit.
    QuitAnswer(bool),
    /// A second `ralphy tray` asked this one to open the window.
    OpenRequest {
        window_visible: bool,
    },
    /// The tray could not start again from the installed path: it keeps running.
    RestartFailed,
}

/// What the shell feeds the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    /// The answer of the `daemon status` probe: whether the daemon answers,
    /// and the consoles its session list counts.
    Probe {
        answers: bool,
        consoles: Consoles,
    },
    /// No daemon answers, and a shutdown of Windows ended the last one. It
    /// comes after each `Probe` while this is so.
    EndedByShutdown,
    LeftClick {
        window_visible: bool,
    },
    Menu(Item),
    /// Whether a `StatusNotifierWatcher` runs, asked once at start: with none,
    /// no tray icon can show (ADR-0097 D9).
    Watcher(bool),
    /// An update put another file at the installed path (ADR-0097 D16).
    InstalledChanged,
    /// `ralphy uninstall` asked this tray to exit; it stops the daemon itself (ADR-0097 D24).
    ExitRequested,
    /// The icon's entry holds a promotion value now, ours or the user's (D17).
    Promoted,
}

/// What the controller asks the shell to do, in order. When `StopDaemon`
/// fails, the shell feeds `Item::StopRefused` back and drops the actions
/// that follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    StartDaemon,
    /// Ask whether Quit may close the consoles; the shell feeds `Item::QuitAnswer`.
    AskBeforeStop(Consoles),
    StopDaemon,
    OpenWindow,
    FocusWindow,
    CloseWindow,
    ToggleLogin,
    Exit,
    Show(Shown, MenuState),
    /// Tell the person, once, that this desktop shows no tray icon.
    NoticeNoIcon,
    /// Keep the icon on the taskbar; the shell feeds `Input::Promoted` once it is settled.
    PromoteIcon,
    /// Start the tray again from the installed path with no window. When it
    /// fails, the shell feeds `Item::RestartFailed` and drops the `Exit` that follows.
    RestartFromInstalled,
}

/// The consoles of the daemon, as the session list that `daemon stop` reads counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consoles {
    /// No console is open, or no daemon runs.
    None,
    Open(usize),
    /// The daemon runs but gave no list.
    Unknown,
}

/// What Quit does with no question: stop the daemon, close the window, exit.
const STOP_AND_EXIT: [Action; 3] = [Action::StopDaemon, Action::CloseWindow, Action::Exit];

/// The choices `run` makes for the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    /// The first time the daemon answers, open the window.
    pub(crate) open_on_start: bool,
    /// Quit can ask in a native dialog; without one, Quit is disabled while
    /// consoles are open (ADR-0097 D6).
    pub(crate) has_dialog: bool,
    /// Keep the icon on the taskbar of Windows 11, where a new icon starts hidden.
    pub(crate) promote: bool,
}

/// The one-time effects that are done and never run again.
#[derive(Debug, Default)]
struct Settled {
    /// The notice that no tray icon can show is sent.
    noticed: bool,
    /// The icon's entry holds a promotion value.
    promoted: bool,
}

/// The tray's state between inputs.
#[derive(Debug)]
pub(crate) struct Controller {
    options: Config,
    shown: Option<Shown>,
    /// The menu the shell shows now.
    menu: Option<MenuState>,
    /// The consoles the last probe counted; unknown before the first one.
    consoles: Consoles,
    /// When the start the tray asked for began, while it lasts.
    starting_since: Option<Instant>,
    probed: bool,
    window_opened: bool,
    /// A second tray asked for the window while the daemon did not answer.
    open_requested: bool,
    settled: Settled,
}

impl Controller {
    pub(crate) fn new(options: Config) -> Self {
        Self {
            options,
            shown: None,
            menu: None,
            consoles: Consoles::Unknown,
            starting_since: None,
            probed: false,
            window_opened: false,
            open_requested: false,
            settled: Settled::default(),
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
            Input::Probe { answers, consoles } => {
                self.consoles = consoles;
                self.probe(answers, now, &mut actions);
                if self.options.promote && !self.settled.promoted {
                    actions.push(Action::PromoteIcon);
                }
            }
            Input::EndedByShutdown => self.start_again(now, &mut actions),
            Input::LeftClick { window_visible } => self.open(window_visible, &mut actions),
            Input::Menu(item) => self.menu(item, now, &mut actions),
            Input::Watcher(online) => self.watcher(online, &mut actions),
            Input::InstalledChanged => {
                actions.extend([Action::RestartFromInstalled, Action::Exit]);
            }
            Input::ExitRequested => actions.extend([Action::CloseWindow, Action::Exit]),
            Input::Promoted => self.settled.promoted = true,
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

    /// The user cancelled the shutdown, or it is still open: Windows refuses
    /// each start until then, so try again (ADR-0097 D5).
    fn start_again(&mut self, now: Instant, actions: &mut Vec<Action>) {
        let waits = self
            .starting_since
            .is_some_and(|since| now.saturating_duration_since(since) < START_AGAIN);
        if !waits {
            self.start(now, actions);
        }
    }

    fn watcher(&mut self, online: bool, actions: &mut Vec<Action>) {
        if !online && !self.settled.noticed {
            self.settled.noticed = true;
            actions.push(Action::NoticeNoIcon);
        }
    }

    fn menu(&mut self, item: Item, now: Instant, actions: &mut Vec<Action>) {
        match item {
            Item::Open { window_visible } => self.open(window_visible, actions),
            Item::OpenRequest { window_visible } => {
                self.open_request(window_visible, now, actions);
            }
            Item::Start => {
                if self.shown() == Shown::Off {
                    self.start(now, actions);
                }
            }
            Item::ToggleLogin => actions.push(Action::ToggleLogin),
            Item::Quit => self.quit(actions),
            Item::QuitAnswer(true) => actions.extend(STOP_AND_EXIT),
            Item::StartFailed => {
                self.starting_since = None;
                self.show(Shown::Off, actions);
            }
            Item::StopRefused | Item::QuitAnswer(false) | Item::RestartFailed => {}
        }
    }

    /// Quit at once with no console open; else ask first, when a dialog can.
    fn quit(&self, actions: &mut Vec<Action>) {
        match self.consoles {
            Consoles::None => actions.extend(STOP_AND_EXIT),
            open if self.options.has_dialog => actions.push(Action::AskBeforeStop(open)),
            // Quit is disabled: nothing can ask before the consoles close.
            Consoles::Open(_) | Consoles::Unknown => {}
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

    /// A person opened Ralphy again: with no daemon, start it, and open the
    /// window when it answers (ADR-0097 D19).
    fn open_request(&mut self, window_visible: bool, now: Instant, actions: &mut Vec<Action>) {
        match self.shown() {
            Shown::On => self.open(window_visible, actions),
            Shown::Starting => self.open_requested = true,
            Shown::Off => {
                self.open_requested = true;
                // Before the first probe the daemon may run: that probe decides.
                if self.probed {
                    self.start(now, actions);
                }
            }
        }
    }

    fn open_on_first_on(&mut self, actions: &mut Vec<Action>) {
        let requested = std::mem::take(&mut self.open_requested);
        if requested || (self.options.open_on_start && !self.window_opened) {
            self.window_opened = true;
            actions.push(Action::OpenWindow);
        }
    }

    fn show(&mut self, shown: Shown, actions: &mut Vec<Action>) {
        let menu = MenuState {
            quit: self.options.has_dialog || self.consoles == Consoles::None,
            ..shown.menu()
        };
        if self.shown != Some(shown) || self.menu != Some(menu) {
            self.shown = Some(shown);
            self.menu = Some(menu);
            actions.push(Action::Show(shown, menu));
        }
    }
}

#[cfg(test)]
mod tests;
