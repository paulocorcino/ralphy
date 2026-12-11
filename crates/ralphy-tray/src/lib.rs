//! The tray: an icon with a menu that starts the daemon, opens the ADE and
//! stops both (ADR-0097). `ralphy-cli` wires it and gives it the owner of
//! each fact; this crate depends on no other workspace crate.

mod browser;
mod controller;
mod dialog;
mod icon;
mod session;
mod shell;
mod single;

use std::fmt;
use std::path::PathBuf;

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
}

impl fmt::Debug for Hooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hooks")
            .field("url", &self.url)
            .field("store", &self.store)
            .finish_non_exhaustive()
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
    match single::acquire(&hooks.store)? {
        Acquired::First(guard) => shell::run(hooks, options, &guard),
        Acquired::Second => {
            tracing::info!("the tray of this account runs already: it opens the window");
            Ok(())
        }
    }
}
