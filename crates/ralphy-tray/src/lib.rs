//! The tray: an icon with a menu that starts the daemon, opens the ADE and
//! stops both (ADR-0097). `ralphy-cli` wires it and gives it the owner of
//! each fact; this crate depends on no other workspace crate.

mod browser;
mod controller;
mod dialog;
mod icon;
mod installed;
#[cfg(windows)]
mod promote;
mod session;
mod shell;
mod single;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};

pub use controller::{Consoles, Options};
pub use session::desktop_session;
use session::SessionFacts;
use single::Acquired;

/// What the composition root gives the tray: the owner of each fact.
pub struct Hooks {
    /// The `daemon status` probe: whether the daemon answers.
    pub answers: Box<dyn FnMut() -> bool>,
    /// The consoles of the session list that `daemon stop` reads.
    pub consoles: Box<dyn FnMut() -> Consoles>,
    /// Start a detached daemon.
    pub start: Box<dyn FnMut() -> Result<()>>,
    /// Stop the daemon through its owner, asking nothing: the tray asked first.
    /// An error keeps the daemon and the tray.
    pub stop: Box<dyn FnMut() -> Result<()>>,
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

/// Whether Quit can ask in a dialog of this system before consoles close.
pub fn has_dialog() -> bool {
    dialog::find().is_some()
}

/// Run the tray until Quit. A second tray of the account asks the first to
/// open the window and returns. With no desktop session it refuses.
pub fn run(hooks: Hooks, options: Options) -> Result<()> {
    desktop_session(&SessionFacts::from_env())?;
    if !cfg!(windows) {
        // Linux and macOS get their shells in a later phase of ADR-0097.
        bail!(
            "the tray does not run on this system yet: \
             run `ralphy daemon` to run the daemon without a tray"
        );
    }
    // Only the update restart starts a tray with no window.
    match acquire(&hooks.store, !options.open_on_start)? {
        Acquired::First(guard) => shell::run(hooks, options, &guard),
        Acquired::Second => {
            tracing::info!("the tray of this account runs already: it opens the window");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{acquire, single, Acquired};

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
}
