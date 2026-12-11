//! The tray's loop: the icon and its menu, events turned into controller
//! inputs, and the controller's actions turned into effects (ADR-0097 D3–D7).

mod pump;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::browser::Browser;
use crate::controller::{Action, Controller, Input, Item, MenuState, Options, Shown};
use crate::session::System;
use crate::single::Guard;
use crate::{icon, notify, Hooks};

/// The longest one turn of the loop waits for events.
const TURN: Duration = Duration::from_millis(100);

/// What the controller's actions do: the hooks, the ADE window and the icon.
pub(crate) struct Effects<'a> {
    pub(crate) start: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) stop: &'a mut dyn FnMut() -> Result<()>,
    /// Open the ADE window, or bring the open one to the front.
    pub(crate) open: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) close: &'a mut dyn FnMut() -> Result<()>,
    pub(crate) show: &'a mut dyn FnMut(Shown, MenuState) -> Result<()>,
    /// Send the desktop notice that no tray icon can show.
    pub(crate) notice: &'a mut dyn FnMut() -> Result<()>,
}

/// What the loop does after one action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum After {
    Next,
    /// Feed this item to the controller and drop the actions that are left.
    Feed(Item),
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
        Action::OpenWindow | Action::FocusWindow => {
            log_on_error((effects.open)(), "opening the ADE window")
        }
        Action::CloseWindow => log_on_error((effects.close)(), "closing the ADE window"),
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
            After::Feed(item)
        }
    }
}

fn log_on_error(result: Result<()>, what: &str) -> After {
    if let Err(e) = result {
        tracing::warn!("{what}: {e:#}");
    }
    After::Next
}

/// Run `actions` in order. A fed item drops the rest and runs its own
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
                After::Feed(item) => {
                    fed = Some(item);
                    break;
                }
                After::Exit => return true,
            }
        }
        let Some(item) = fed else {
            return false;
        };
        actions = controller.step(Input::Menu(item), now);
    }
}

/// Show the icon and run the loop until Quit. With no tray host on the
/// desktop there is no icon: the loop runs for the window and the probe.
pub(crate) fn run(hooks: Hooks, options: Options, guard: &Guard) -> Result<()> {
    // macOS builds the icon only after the application is set up.
    pump::pump(Duration::ZERO);
    let watcher = notify::watcher_online();
    let ui = watcher.then(Ui::build).transpose()?;
    let Hooks {
        mut answers,
        mut start,
        mut stop,
        url,
        store,
    } = hooks;
    let browser = RefCell::new(Browser::new(store));
    let mut open = || browser.borrow_mut().open(&url);
    let mut close = || browser.borrow_mut().close();
    let mut show = |shown, menu| ui.as_ref().map_or(Ok(()), |ui| ui.show(shown, menu));
    let mut notice = notify::send_notice;
    let mut effects = Effects {
        start: start.as_mut(),
        stop: stop.as_mut(),
        open: &mut open,
        close: &mut close,
        show: &mut show,
        notice: &mut notice,
    };
    let mut controller = Controller::new(options);
    let mut last_poll: Option<Instant> = None;
    let mut inputs = vec![Input::Watcher(watcher)];
    loop {
        pump::pump(TURN);
        let now = Instant::now();
        inputs.extend(ui.iter().flat_map(Ui::inputs));
        inputs.extend(open_request(guard));
        if last_poll.is_none_or(|at| now >= controller.next_poll(at)) {
            last_poll = Some(now);
            inputs.push(Input::Probe(answers()));
        }
        for input in inputs.drain(..) {
            let actions = controller.step(input, now);
            if perform(&mut controller, actions, &mut effects, now) {
                return Ok(());
            }
        }
    }
}

/// The request a second tray of the account left, if any.
fn open_request(guard: &Guard) -> Option<Input> {
    match guard.take_open_request() {
        Ok(true) => Some(Input::Menu(Item::OpenRequest {
            window_visible: false,
        })),
        Ok(false) => None,
        Err(e) => {
            tracing::warn!("reading the request of another tray: {e:#}");
            None
        }
    }
}

/// The icon and the menu items whose state changes.
struct Ui {
    icon: TrayIcon,
    open: MenuItem,
    start: MenuItem,
    quit: MenuItem,
}

impl Ui {
    fn build() -> Result<Self> {
        let open = MenuItem::new("Open", false, None);
        let start = MenuItem::new("Start", false, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &start, &quit])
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
