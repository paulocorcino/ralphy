//! What `ralphy daemon` says about the tray in a desktop session, so a daemon
//! with no icon does not look like a fault (ADR-0097 D23).

use std::path::Path;

use anyhow::Result;

use super::login_choice::{self, LoginChoice};

/// Whether the icon shows, and whether the user wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Presence {
    Running,
    NotRunning,
    /// Not running, as `daemon install --no-tray` asked.
    Refused,
}

fn presence(store: &Path) -> Result<Presence> {
    if ralphy_tray::is_running(store)? {
        return Ok(Presence::Running);
    }
    Ok(match login_choice::load(store)? {
        Some(LoginChoice::DaemonOnly) => Presence::Refused,
        None | Some(LoginChoice::Tray | LoginChoice::Off) => Presence::NotRunning,
    })
}

/// The `daemon status` line of the tray; none where no tray can show.
/// `scripts/update-ralphy.ps1` starts the tray when it says "not running".
pub(crate) fn status_line(store: &Path) -> Option<&'static str> {
    super::in_desktop_session().then(|| line_of(store))
}

fn line_of(store: &Path) -> &'static str {
    match presence(store) {
        Ok(Presence::Running) => "tray: running",
        Ok(Presence::NotRunning) => "tray: not running; run `ralphy open` to show its icon",
        Ok(Presence::Refused) => "tray: turned off; run `ralphy open` to show its icon",
        Err(e) => {
            tracing::warn!("could not read whether the tray runs: {e:#}");
            "tray: unknown"
        }
    }
}

/// The line a daemon started in a `terminal` prints when no icon shows.
pub(crate) fn hint(store: &Path, terminal: bool) -> Option<&'static str> {
    let shown = terminal && super::in_desktop_session();
    shown.then(|| hint_of(store)).flatten()
}

fn hint_of(store: &Path) -> Option<&'static str> {
    matches!(presence(store), Ok(Presence::NotRunning)).then_some(
        "Ralphy runs in this terminal with no tray icon. To show the icon, run: ralphy open",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemon_names_ralphy_open_only_when_the_icon_is_missed() {
        let store = tempfile::tempdir().expect("a temp store");
        let store = store.path();
        assert!(line_of(store).starts_with("tray: not running"));
        assert!(hint_of(store).is_some_and(|hint| hint.contains("ralphy open")));
        assert_eq!(hint(store, false), None, "a log gets no hint");

        login_choice::save(store, LoginChoice::DaemonOnly).expect("record");
        assert!(line_of(store).starts_with("tray: turned off"));
        assert_eq!(hint_of(store), None, "the user chose no icon");

        let lock = std::fs::File::create(store.join("tray.lock")).expect("the lock file");
        lock.try_lock().expect("the lock of a running tray");
        assert_eq!(line_of(store), "tray: running");
        assert_eq!(hint_of(store), None);
    }
}
