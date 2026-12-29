//! The tray: an icon with a menu that starts the daemon, opens the ADE and
//! stops both (ADR-0097). `ralphy-cli` wires it and gives it the owner of
//! each fact; this crate depends on no other workspace crate.

mod browser;
mod controller;
mod dialog;
mod icon;
mod installed;
mod notify;
#[cfg(windows)]
mod promote;
mod session;
mod shell;
mod single;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Result;

pub use browser::{file_url, launch_app_window, open_once, Target};
use controller::Config;
pub use controller::Consoles;
pub use session::{desktop_session, SessionFacts};
use single::Acquired;

/// The choices the composition root makes for the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The first time the daemon answers, open the window.
    pub open_on_start: bool,
}

/// What the composition root gives the tray: the owner of each fact.
pub struct Hooks {
    /// The `daemon status` probe: whether the daemon answers.
    pub answers: Box<dyn FnMut() -> bool>,
    /// Whether a shutdown of Windows ended the daemon that ran last.
    pub ended_by_shutdown: Box<dyn FnMut() -> bool>,
    /// The consoles of the session list that `daemon stop` reads.
    pub consoles: Box<dyn FnMut() -> Consoles>,
    /// Start a detached daemon.
    pub start: Box<dyn FnMut() -> Result<()>>,
    /// Stop the daemon through its owner, asking nothing: the tray asked first.
    /// An error keeps the daemon and the tray.
    pub stop: Box<dyn FnMut() -> Result<()>>,
    /// Whether the tray has its login entry.
    pub starts_at_login: Box<dyn FnMut() -> Result<bool>>,
    /// Write or remove the login entry, and record the choice of the user.
    pub set_login: Box<dyn FnMut(bool) -> Result<()>>,
    /// What the first window opens: the setup page while the first-run setup
    /// is pending, else the ADE address. Every later window opens `url`.
    pub first_target: Box<dyn FnMut() -> Result<Target>>,
    /// The ADE address.
    pub url: String,
    /// The store of this account: the lock, the request file and the browser profile.
    pub store: PathBuf,
    /// The path an update writes the new binary to, which the tray starts again from.
    pub installed: PathBuf,
    /// Start a program with no console, outside the job of the tray.
    pub spawn_detached: SpawnHook,
}

/// Start `program` with `args`, the hook of `Hooks::spawn_detached`.
type SpawnHook = Box<dyn FnMut(&Path, &[&str]) -> Result<()>>;

impl fmt::Debug for Hooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hooks")
            .field("url", &self.url)
            .field("store", &self.store)
            .field("installed", &self.installed)
            .finish_non_exhaustive()
    }
}

/// How long a tray started again after an update waits for the old one to exit.
const LOCK_WAIT: Duration = Duration::from_secs(10);
const LOCK_RETRY: Duration = Duration::from_millis(100);

/// Take the tray lock. A tray an update started again (`restarted`) waits for
/// the old tray to exit, and drops the open request its own tries left.
fn acquire(store: &Path, restarted: bool) -> Result<Acquired> {
    let deadline = Instant::now() + LOCK_WAIT;
    loop {
        match single::acquire(store)? {
            Acquired::Second if restarted && Instant::now() < deadline => {
                std::thread::sleep(LOCK_RETRY);
            }
            Acquired::Second => return Ok(Acquired::Second),
            Acquired::First(guard) => {
                if restarted {
                    guard.take_open_request()?;
                }
                return Ok(Acquired::First(guard));
            }
        }
    }
}

/// Whether the tray of the account that owns `store` runs.
pub fn is_running(store: &Path) -> Result<bool> {
    single::is_held(store)
}

/// What a request to exit did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitRequest {
    NotRunning,
    Exited,
    /// The tray did not exit in time: it is busy, or too old to know the request.
    StillRunning,
}

/// Ask the tray of `store` to exit, and wait at most `wait` until it has. It
/// closes its window and leaves the daemon alone.
pub fn request_exit(store: &Path, wait: Duration) -> Result<ExitRequest> {
    if !is_running(store)? {
        return Ok(ExitRequest::NotRunning);
    }
    single::request_exit(store)?;
    let deadline = Instant::now() + wait;
    while is_running(store)? {
        if Instant::now() >= deadline {
            single::withdraw_exit(store)?;
            return Ok(ExitRequest::StillRunning);
        }
        std::thread::sleep(LOCK_RETRY);
    }
    Ok(ExitRequest::Exited)
}

/// Run the tray until Quit. A second tray of the account asks the first to
/// open the window and returns. With no desktop session it refuses.
pub fn run(hooks: Hooks, options: Options) -> Result<()> {
    desktop_session(&SessionFacts::from_env())?;
    // An update restart and a login start open no window: each may wait for an old tray.
    match acquire(&hooks.store, !options.open_on_start)? {
        Acquired::First(guard) => {
            let dialog = dialog::find();
            let config = Config {
                open_on_start: options.open_on_start,
                has_dialog: dialog.is_some(),
                promote: cfg!(windows),
            };
            shell::run(hooks, config, dialog, &guard)
        }
        Acquired::Second => {
            tracing::info!("the tray of this account runs already: it opens the window");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{acquire, request_exit, single, Acquired, ExitRequest};

    #[test]
    fn a_restarted_tray_waits_for_the_old_one_to_exit() {
        let store = tempfile::tempdir().expect("a temp store");
        let Acquired::First(old) = single::acquire(store.path()).expect("the old tray") else {
            panic!("the old tray is the first");
        };
        let exits = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(old);
        });
        let restarted = acquire(store.path(), true).expect("the restarted tray");
        exits.join().expect("the old tray exits");
        let Acquired::First(guard) = restarted else {
            panic!("the restarted tray waits and becomes the first");
        };
        assert!(
            !guard.take_open_request().expect("reading the request"),
            "no window opens"
        );
    }

    #[test]
    fn an_exit_request_waits_for_the_tray_to_go() {
        let store = tempfile::tempdir().expect("a temp store");
        let ask = |wait| request_exit(store.path(), wait).expect("the request");
        assert_eq!(ask(Duration::ZERO), ExitRequest::NotRunning);
        let Acquired::First(tray) = single::acquire(store.path()).expect("the tray") else {
            panic!("the tray is the first");
        };
        assert_eq!(ask(Duration::ZERO), ExitRequest::StillRunning);
        assert!(
            !tray.take_exit_request().expect("reading the request"),
            "a request that timed out is taken back"
        );
        let exits = std::thread::spawn(move || {
            while !tray.take_exit_request().expect("reading the request") {
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        assert_eq!(ask(Duration::from_secs(30)), ExitRequest::Exited);
        exits.join().expect("the tray exits");
    }
}
