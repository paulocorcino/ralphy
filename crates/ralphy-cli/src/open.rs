//! `ralphy open`: what the menu entry does, from a terminal (ADR-0097 D19). It
//! starts the tray, which starts the daemon and opens the ADE, and returns once
//! the daemon answers. A tray that runs already opens the window itself.

use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Result};
use ralphy_daemon::{auth, autostart};

use crate::daemon::{self, describe, restart};
use crate::tray;

/// Longer than the 20 s the tray itself waits for a daemon it started.
const START_TIMEOUT: Duration = Duration::from_secs(25);
const POLL: Duration = Duration::from_millis(100);

pub(crate) fn run() -> Result<()> {
    ralphy_tray::desktop_session(&ralphy_tray::SessionFacts::from_env())?;
    refuse_elevated(cfg!(windows), ralphy_proc_util::elevated::runs_elevated())?;
    let store = auth::store_dir()?;
    let port = daemon::daemon_port(&store);
    let exe = ralphy_proc_util::exe::running_exe()?;
    let log = store.join(autostart::TRAY_LOG_NAME);
    let line = open_with(
        || tray::spawn_logged(&exe, &["tray"], &log),
        || restart::started(|| describe::answers(&store, port), START_TIMEOUT, POLL),
        port,
        &log,
    )?;
    outln!("{line}");
    Ok(())
}

/// A daemon started from an administrator window would run as administrator.
fn refuse_elevated(on_windows: bool, elevated: bool) -> Result<()> {
    if on_windows && elevated {
        bail!(
            "this is an administrator window, and Ralphy would run as administrator: \
             open Ralphy from the Start menu, or run ralphy open in a normal window"
        );
    }
    Ok(())
}

/// Start the tray, wait for the daemon, and return the line that names the ADE.
fn open_with(
    start_tray: impl FnOnce() -> Result<()>,
    daemon_answers: impl FnOnce() -> bool,
    port: u16,
    log: &Path,
) -> Result<String> {
    start_tray()?;
    if !daemon_answers() {
        bail!(
            "no answer from the daemon within {} s: see {} and daemon.log beside it",
            START_TIMEOUT.as_secs(),
            log.display()
        );
    }
    Ok(format!("Ralphy is running: {}", daemon::ade_address(port)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_starts_the_tray_and_names_the_ade_or_the_log() {
        let started = std::cell::Cell::new(0);
        let open = |answers: bool| {
            let start = || {
                started.set(started.get() + 1);
                Ok(())
            };
            open_with(start, || answers, 7258, Path::new("tray.log"))
        };
        let line = open(true).expect("the daemon answers");
        assert_eq!(line, "Ralphy is running: http://127.0.0.1:7258/");
        let error = open(false).expect_err("no daemon answers").to_string();
        assert!(error.contains("tray.log"), "{error}");
        assert_eq!(
            started.get(),
            2,
            "a daemon that answers still gets its tray"
        );
    }

    #[test]
    fn only_a_windows_administrator_window_is_refused() {
        let error = refuse_elevated(true, true)
            .expect_err("refused")
            .to_string();
        assert!(error.contains("Start menu"), "{error}");
        assert!(refuse_elevated(true, false).is_ok());
        assert!(refuse_elevated(false, true).is_ok(), "root on Linux");
    }
}
