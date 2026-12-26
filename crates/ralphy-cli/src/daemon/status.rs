//! `ralphy daemon status`: who the daemon is, where it listens and how it starts.

use std::path::Path;

use anyhow::Result;
use ralphy_daemon::identity::{self, format_status_line};
use ralphy_daemon::{auth, password, totp};

use super::{locate, setup_link};
use crate::tray::presence;

/// Print the daemon's identity and listener hint, or a setup hint when the
/// daemon has not been baptized yet.
pub(super) fn print(port: u16) -> Result<()> {
    match identity::load_current()? {
        Some(id) => outln!("{}", format_status_line(&id)),
        None => outln!("not set up — run `ralphy daemon setup`"),
    }
    let store = auth::store_dir()?;
    let bind = locate::listen_bind(None, &store.join("daemon.toml"))?;
    outln!("{}", setup_link::status_line(&store, bind, port)?);
    let secrets = [
        ("access token", auth::token_path_in(&store), "set"),
        ("totp", totp::seed_path_in(&store), "enrolled"),
        ("password", password::password_path_in(&store), "set"),
    ];
    for (name, file, set) in secrets {
        outln!("{name}: {}", kept(&file, set));
    }
    outln!("{}", listener_line(port));
    if let Some(line) = presence::status_line(&store) {
        outln!("{line}");
    }
    print_autostart();
    Ok(())
}

/// `set` when the secret in `file` exists, which is asked without opening it: the other lines are
/// needed the most when a secret does not open.
fn kept(file: &Path, set: &str) -> String {
    match file.try_exists() {
        Ok(true) => set.to_owned(),
        Ok(false) => format!("not {set}"),
        Err(e) => {
            tracing::warn!(error = %e, file = %file.display(), "cannot check a secret file");
            "unknown".to_owned()
        }
    }
}

fn print_autostart() {
    match ralphy_daemon::autostart::status() {
        Ok(st) => {
            for line in autostart_lines(st) {
                outln!("{line}");
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to probe daemon autostart status");
            outln!("autostart: unknown");
        }
    }
}

/// The address of the ADE that the daemon on `port` serves to this computer.
pub(crate) fn ade_address(port: u16) -> String {
    format!("http://127.0.0.1:{port}/")
}

/// The line of `daemon status` that names the ADE address.
pub(crate) fn listener_line(port: u16) -> String {
    format!("listener: {}", ade_address(port))
}

/// The status lines of the autostart registration.
pub(super) fn autostart_lines(st: ralphy_daemon::autostart::AutostartStatus) -> Vec<&'static str> {
    let mut lines = vec![match (st.registered, st.turned_off) {
        (true, true) => "autostart: turned off in Task Manager (Startup apps)",
        (true, false) => "autostart: registered",
        (false, _) => "autostart: not registered",
    }];
    if st.old_registration {
        lines.push(
            "autostart: an entry from an earlier version is still in the registry; \
             run `ralphy daemon install` to remove it",
        );
    }
    lines
}
