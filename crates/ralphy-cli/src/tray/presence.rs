//! What `ralphy daemon` says about the tray in a desktop session, so a daemon
//! with no icon does not look like a fault (ADR-0097 D23).

use std::path::Path;

use anyhow::Result;

/// The `daemon status` line of the tray; none where no tray can show.
pub(crate) fn status_line(store: &Path) -> Option<&'static str> {
    super::in_desktop_session().then(|| line_of(ralphy_tray::is_running(store)))
}

fn line_of(running: Result<bool>) -> &'static str {
    match running {
        Ok(true) => "tray: running",
        Ok(false) => "tray: not running; run `ralphy open` to show its icon",
        Err(e) => {
            tracing::warn!("could not read whether the tray runs: {e:#}");
            "tray: unknown"
        }
    }
}

/// The line a daemon started in a `terminal` prints when no icon shows.
pub(crate) fn hint(store: &Path, terminal: bool) -> Option<&'static str> {
    let shown = terminal && super::in_desktop_session();
    shown
        .then(|| hint_of(&ralphy_tray::is_running(store)))
        .flatten()
}

fn hint_of(running: &Result<bool>) -> Option<&'static str> {
    matches!(running, Ok(false)).then_some(
        "Ralphy runs in this terminal with no tray icon. To show the icon, run: ralphy open",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemon_names_ralphy_open_only_when_no_tray_runs() {
        assert_eq!(line_of(Ok(true)), "tray: running");
        assert_eq!(hint_of(&Ok(true)), None);
        assert!(line_of(Ok(false)).contains("ralphy open"));
        assert!(hint_of(&Ok(false)).is_some_and(|hint| hint.contains("ralphy open")));
        assert_eq!(hint(Path::new("store"), false), None, "a log gets no hint");
    }
}
