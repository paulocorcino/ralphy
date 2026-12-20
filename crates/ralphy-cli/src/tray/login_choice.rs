//! Whether the tray starts at login, as the user chose it: one word in the
//! `tray-login` file of the store (ADR-0097 D20). No file means no choice yet,
//! and then the tray starts at login.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use ralphy_daemon::owner_only;

/// What the user chose to start at login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginChoice {
    /// The tray, which starts the daemon.
    Tray,
    /// The daemon with no tray: `daemon install --no-tray`, or a removed tray.
    DaemonOnly,
    /// No tray, and no daemon put in its place.
    Off,
}

impl LoginChoice {
    fn word(self) -> &'static str {
        match self {
            LoginChoice::Tray => "tray",
            LoginChoice::DaemonOnly => "daemon-only",
            LoginChoice::Off => "off",
        }
    }
}

fn choice_path(store: &Path) -> PathBuf {
    store.join("tray-login")
}

/// The choice recorded in `store`, or `None` when the user made none.
pub(crate) fn load(store: &Path) -> Result<Option<LoginChoice>> {
    let path = choice_path(store);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let known = [LoginChoice::Tray, LoginChoice::DaemonOnly, LoginChoice::Off];
    match known.into_iter().find(|c| c.word() == text.trim()) {
        Some(choice) => Ok(Some(choice)),
        None => bail!("{} holds an unknown choice: {text:?}", path.display()),
    }
}

/// Record `choice` in `store`, creating the store.
pub(crate) fn save(store: &Path, choice: LoginChoice) -> Result<()> {
    owner_only::create_owner_only_dir(store)?;
    owner_only::write_owner_only(&choice_path(store), choice.word().as_bytes())
}

/// What `tray install` does with the login entry of the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoginStep {
    Write,
    Remove,
    /// The user chose no tray at login before, and said nothing now.
    Leave,
}

/// The flag of this install decides; with no flag, the recorded choice does.
pub(super) fn login_step(asked: Option<bool>, recorded: Option<LoginChoice>) -> LoginStep {
    match (asked, recorded) {
        (Some(true), _) | (None, None | Some(LoginChoice::Tray)) => LoginStep::Write,
        (Some(false), _) => LoginStep::Remove,
        (None, Some(LoginChoice::DaemonOnly | LoginChoice::Off)) => LoginStep::Leave,
    }
}
