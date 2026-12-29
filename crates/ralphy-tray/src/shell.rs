//! The tray's loop: the icon and its menu, events turned into controller
//! inputs, and the controller's actions turned into effects (ADR-0097 D3–D7).

mod pump;

use std::cell::RefCell;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::browser::{Browser, Target};
use crate::controller::{Action, Config, Consoles, Controller, Input, Item, MenuState, Shown};
use crate::dialog::Dialog;
use crate::installed::Watch;
use crate::session::System;
use crate::single::Guard;
use crate::{dialog, icon, notify, Hooks};

/// The longest one turn of the loop waits for events.
const TURN: Duration = Duration::from_millis(100);

/// What the controller's actions do: the hooks, the ADE window and the icon.
pub(crate) struct Effects<'a> {
    pub(crate) start: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) stop: &'a mut dyn FnMut() -> Result<()>,
    /// Ask whether Quit may close the consoles; true is yes.
    pub(crate) ask: &'a mut dyn FnMut(Consoles) -> bool,
    /// Open the ADE window, or bring the open one to the front.
    pub(crate) open: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) close: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) toggle_login: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) show: &'a mut dyn FnMut(Shown, MenuState) -> Result<()>,
    /// Send the desktop notice that no tray icon can show.
    pub(crate) notice: &'a mut dyn FnMut() -> Result<()>,
    /// Keep the icon on the taskbar; true once its entry is settled.
    pub(crate) promote: &'a mut dyn FnMut() -> bool,
    /// Start the tray again from the installed path with no window.
    pub(crate) restart: &'a mut dyn FnMut() -> Result<()>,
}

/// What the loop does after one action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum After {
    Next,
    /// Feed this input to the controller and drop the actions that are left.
    Feed(Input),
    Exit,
}

/// Run one action.
pub(crate) fn dispatch(action: Action, effects: &mut Effects<'_>) -> After {
    match action {
        Action::StartDaemon => {
            feed_on_error((effects.start)(), "starting the daemon", Item::StartFailed)
        }
        Action::StopDaemon => {
            feed_on_error((effects.stop)(), "stopping the daemon", Item::StopRefused)
        }
        Action::AskBeforeStop(consoles) => {
            After::Feed(Input::Menu(Item::QuitAnswer((effects.ask)(consoles))))
        }
        Action::PromoteIcon if (effects.promote)() => After::Feed(Input::Promoted),
        Action::PromoteIcon => After::Next,
        Action::RestartFromInstalled => feed_on_error(
            (effects.restart)(),
            "starting the tray again from the installed path",
            Item::RestartFailed,
        ),
        Action::OpenWindow | Action::FocusWindow => {
            log_on_error((effects.open)(), "opening the ADE window")
        }
        Action::CloseWindow => log_on_error((effects.close)(), "closing the ADE window"),
        Action::ToggleLogin => {
            log_on_error((effects.toggle_login)(), "changing the start at login")
        }
        Action::Show(shown, menu) => {
            log_on_error((effects.show)(shown, menu), "showing the tray state")
        }
        Action::NoticeNoIcon => {
            tracing::warn!(
                "the tray icon cannot show on this desktop; run ralphy daemon stop to stop Ralphy"
            );
            log_on_error((effects.notice)(), "sending the desktop notice")
        }
        Action::Exit => After::Exit,
    }
}

fn feed_on_error(result: Result<()>, what: &str, item: Item) -> After {
    match result {
        Ok(()) => After::Next,
        Err(e) => {
            tracing::warn!("{what}: {e:#}");
            After::Feed(Input::Menu(item))
        }
    }
}

fn log_on_error(result: Result<()>, what: &str) -> After {
    if let Err(e) = result {
        tracing::warn!("{what}: {e:#}");
    }
    After::Next
}

/// Run `actions` in order. A fed input drops the rest and runs its own
/// actions. True when the tray exits.
pub(crate) fn perform(
    controller: &mut Controller,
    actions: Vec<Action>,
    effects: &mut Effects<'_>,
    now: Instant,
) -> bool {
    let mut actions = actions;
    loop {
        let mut fed = None;
        for action in actions {
            match dispatch(action, effects) {
                After::Next => {}
                After::Feed(input) => {
                    fed = Some(input);
                    break;
                }
                After::Exit => return true,
            }
        }
        let Some(input) = fed else {
            return false;
        };
        actions = controller.step(input, now);
    }
}

/// Show the icon and run the loop until Quit. With no tray host on the
/// desktop there is no icon: the loop runs for the window and the probe.
pub(crate) fn run(
    hooks: Hooks,
    config: Config,
    found: Option<Dialog>,
    guard: &Guard,
) -> Result<()> {
    // macOS builds the icon only after the application is set up.
    pump::pump(Duration::ZERO);
    let watcher = notify::watcher_online();
    let ui = watcher.then(Ui::build).transpose()?;
    let Hooks {
        mut answers,
        mut ended_by_shutdown,
        mut consoles,
        mut start,
        mut stop,
        starts_at_login,
        mut set_login,
        mut first_target,
        url,
        store,
        installed,
        mut spawn_detached,
    } = hooks;
    let browser = RefCell::new(Browser::new(store));
    let mut first = true;
    let mut open = || {
        let target = window_target(std::mem::take(&mut first), first_target.as_mut(), &url);
        browser.borrow_mut().open(&target)
    };
    let mut close = || browser.borrow_mut().close();
    let mut show = |shown, menu| ui.as_ref().map_or(Ok(()), |ui| ui.show(shown, menu));
    let starts_at_login = RefCell::new(starts_at_login);
    let show_login = || {
        if let Some(ui) = &ui {
            ui.show_login(&starts_at_login.borrow_mut()());
        }
    };
    let mut toggle_login = || {
        let toggled = toggle(starts_at_login.borrow_mut().as_mut(), set_login.as_mut());
        // The click changed the check mark by itself: show what is true now.
        show_login();
        toggled
    };
    let mut notice = notify::send_notice;
    let mut ask = |open| found.is_some_and(|d| dialog::ask(d, open));
    let watch = Watch::new(installed);
    let mut promote = || promote_icon(watch.path());
    let mut restart = || restart_from(&watch, spawn_detached.as_mut());
    let mut effects = Effects {
        start: start.as_mut(),
        stop: stop.as_mut(),
        ask: &mut ask,
        open: &mut open,
        close: &mut close,
        toggle_login: &mut toggle_login,
        show: &mut show,
        notice: &mut notice,
        promote: &mut promote,
        restart: &mut restart,
    };
    let mut controller = Controller::new(config);
    let mut last_poll: Option<Instant> = None;
    let mut pending = vec![Input::Watcher(watcher)];
    loop {
        pump::pump(TURN);
        let now = Instant::now();
        let mut events = std::mem::take(&mut pending);
        events.extend(ui.iter().flat_map(Ui::inputs));
        events.extend(requests(guard));
        let due = last_poll.is_none_or(|at| now >= controller.next_poll(at));
        let (inputs, polled) = turn_inputs(events, due, || {
            let probed = probe(answers.as_mut(), consoles.as_mut());
            poll(probed, ended_by_shutdown.as_mut(), &watch)
        });
        if polled {
            last_poll = Some(now);
            show_login();
        }
        for input in inputs {
            let actions = controller.step(input, now);
            if perform(&mut controller, actions, &mut effects, now) {
                return Ok(());
            }
        }
    }
}

/// Change the login entry to the other state than the one on disk, not than the check mark.
fn toggle(
    starts_at_login: &mut dyn FnMut() -> Result<bool>,
    set_login: &mut dyn FnMut(bool) -> Result<()>,
) -> Result<()> {
    let on = starts_at_login()?;
    set_login(!on)
}

/// What a window opens: the first one asks `first_target`, and opens the
/// ADE address when it fails.
fn window_target(
    first: bool,
    first_target: &mut dyn FnMut() -> Result<Target>,
    url: &str,
) -> Target {
    if !first {
        return Target::Address(url.to_owned());
    }
    first_target().unwrap_or_else(|e| {
        tracing::warn!("opening the ADE instead of the setup: {e:#}");
        Target::Address(url.to_owned())
    })
}

/// The inputs of one turn, and whether it polled: the poll's inputs come
/// first when a poll is `due` or a Quit is among `events`, so the Quit question
/// counts the consoles open now.
fn turn_inputs(
    events: Vec<Input>,
    due: bool,
    poll: impl FnOnce() -> Vec<Input>,
) -> (Vec<Input>, bool) {
    if !due && !events.contains(&Input::Menu(Item::Quit)) {
        return (events, false);
    }
    let mut inputs = poll();
    inputs.extend(events);
    (inputs, true)
}

/// The inputs of one poll: what the probe found, the end of a silent daemon by
/// a shutdown, and a new binary at the installed path.
fn poll(probed: Input, ended_by_shutdown: &mut dyn FnMut() -> bool, watch: &Watch) -> Vec<Input> {
    let mut inputs = vec![probed];
    if matches!(probed, Input::Probe { answers: false, .. }) && ended_by_shutdown() {
        inputs.push(Input::EndedByShutdown);
    }
    if watch.changed() {
        inputs.push(Input::InstalledChanged);
    }
    inputs
}

/// Start the tray again from the installed path, never the running file.
fn restart_from(
    watch: &Watch,
    spawn_detached: &mut dyn FnMut(&Path, &[&str]) -> Result<()>,
) -> Result<()> {
    let (program, args) = watch.restart_command();
    tracing::info!(
        "an update changed {}: the tray starts again from it",
        program.display()
    );
    spawn_detached(program, &args)
}

/// Keep the icon of `installed` on the taskbar; true once its entry is settled.
#[cfg(windows)]
fn promote_icon(installed: &Path) -> bool {
    use crate::promote::{promote_under, NOTIFY_ICON_SETTINGS};

    settled(promote_under(NOTIFY_ICON_SETTINGS, installed))
}

/// Whether the tray stops asking: the entry holds a value, or the registry refuses.
#[cfg(windows)]
fn settled(promotion: Result<crate::promote::Promotion>) -> bool {
    use crate::promote::Promotion;

    match promotion {
        Ok(Promotion::NoEntry) => false,
        Ok(promotion) => {
            tracing::info!(?promotion, "the entry of the tray icon");
            true
        }
        Err(e) => {
            tracing::warn!("keeping the tray icon on the taskbar: {e:#}");
            true
        }
    }
}

/// Only Windows hides a new tray icon.
#[cfg(not(windows))]
fn promote_icon(_installed: &Path) -> bool {
    true
}

/// Probe the daemon; its consoles are read only when it answers.
fn probe(answers: &mut dyn FnMut() -> bool, consoles: &mut dyn FnMut() -> Consoles) -> Input {
    let answers = answers();
    let consoles = if answers { consoles() } else { Consoles::None };
    Input::Probe { answers, consoles }
}

/// The requests other processes left for this tray. Exit comes first, so no
/// window opens on the way out.
fn requests(guard: &Guard) -> Vec<Input> {
    let open = Input::Menu(Item::OpenRequest {
        window_visible: false,
    });
    [
        (guard.take_exit_request(), Input::ExitRequested),
        (guard.take_open_request(), open),
    ]
    .into_iter()
    .filter_map(|(taken, input)| match taken {
        Ok(asked) => asked.then_some(input),
        Err(e) => {
            tracing::warn!("reading a request to this tray: {e:#}");
            None
        }
    })
    .collect()
}

/// The icon and the menu items whose state changes.
struct Ui {
    icon: TrayIcon,
    open: MenuItem,
    start: MenuItem,
    login: CheckMenuItem,
    quit: MenuItem,
}

impl Ui {
    fn build() -> Result<Self> {
        let open = MenuItem::new("Open", false, None);
        let start = MenuItem::new("Start", false, None);
        let login = CheckMenuItem::new("Start at login", true, false, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &start, &login, &quit])
            .context("building the tray menu")?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(menu_on_left_click(System::current()))
            .with_tooltip("Ralphy")
            .with_icon(state_icon(Shown::Off)?)
            .build()
            .context("building the tray icon")?;
        Ok(Self {
            icon,
            open,
            start,
            login,
            quit,
        })
    }

    fn show(&self, shown: Shown, menu: MenuState) -> Result<()> {
        self.icon
            .set_icon(Some(state_icon(shown)?))
            .context("changing the tray icon")?;
        self.open.set_enabled(menu.open);
        self.start.set_enabled(menu.start);
        self.quit.set_enabled(menu.quit);
        Ok(())
    }

    /// Check the login item, or disable it when its state cannot be read.
    fn show_login(&self, on: &Result<bool>) {
        self.login.set_enabled(on.is_ok());
        match on {
            Ok(on) if *on != self.login.is_checked() => self.login.set_checked(*on),
            Ok(_) => {}
            Err(e) => tracing::warn!("reading the start at login: {e:#}"),
        }
    }

    /// The clicks and the menu items chosen since the last turn. The shell
    /// cannot see the ADE window; `Browser::open` brings an open one to the front.
    fn inputs(&self) -> Vec<Input> {
        let clicks = TrayIconEvent::receiver()
            .try_iter()
            .filter(is_left_click)
            .map(|_| Input::LeftClick {
                window_visible: false,
            });
        let items = MenuEvent::receiver()
            .try_iter()
            .filter_map(|event| self.item(&event))
            .map(Input::Menu);
        clicks.chain(items).collect()
    }

    fn item(&self, event: &MenuEvent) -> Option<Item> {
        let id = event.id();
        if id == self.open.id() {
            Some(Item::Open {
                window_visible: false,
            })
        } else if id == self.start.id() {
            Some(Item::Start)
        } else if id == self.login.id() {
            Some(Item::ToggleLogin)
        } else if id == self.quit.id() {
            Some(Item::Quit)
        } else {
            None
        }
    }
}

/// Whether a left click shows the menu. ADR-0097 D7: on macOS a click shows
/// the menu; elsewhere a left click is Open.
fn menu_on_left_click(system: System) -> bool {
    match system {
        System::Macos => true,
        System::Windows | System::Linux => false,
    }
}

fn is_left_click(event: &TrayIconEvent) -> bool {
    matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
    )
}

fn state_icon(shown: Shown) -> Result<Icon> {
    Icon::from_rgba(icon::rgba(shown).to_vec(), icon::SIDE, icon::SIDE)
        .context("making the tray icon")
}

#[cfg(test)]
mod tests;
