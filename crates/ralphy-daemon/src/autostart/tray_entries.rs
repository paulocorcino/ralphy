//! The tray's menu and login entries, and a login plan applied to them
//! (ADR-0097 D10, D12, D14). Each folder is passed in, so a test uses its own.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::login_plan::{LoginEntry, LoginPlan};
use super::{launcher_shortcut, windows_shortcut, Shortcut};

/// The file name of the tray's shortcut, in the Start menu and in the Startup folder.
pub const TRAY_SHORTCUT_NAME: &str = "Ralphy.lnk";

/// The file in the store that the tray's output is appended to.
pub const TRAY_LOG_NAME: &str = "tray.log";

/// The shortcut in `dir` that opens `ralphy tray` through the launcher beside
/// `program`, its output appended to `tray.log` in `store`.
pub fn tray_shortcut(program: &Path, store: &Path, dir: &Path) -> Shortcut {
    let log = store.join(TRAY_LOG_NAME);
    // A Windows path cannot hold a double quote, so quoting is enough.
    let arguments = format!("--log \"{}\" tray", log.display());
    launcher_shortcut(
        program,
        &dir.join(TRAY_SHORTCUT_NAME),
        arguments,
        "Opens the Ralphy tray",
    )
}

/// What the Windows entries open and the folders they go in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WindowsEntries {
    /// The installed `ralphy.exe`.
    pub(crate) program: PathBuf,
    pub(crate) store: PathBuf,
    pub(crate) daemon_log: PathBuf,
    /// The Start menu Programs folder.
    pub(crate) programs_dir: PathBuf,
    pub(crate) startup_dir: PathBuf,
}

impl WindowsEntries {
    /// The shortcut of a Windows login entry.
    fn login_shortcut(&self, entry: LoginEntry) -> Result<Shortcut> {
        match entry {
            LoginEntry::DaemonStartup => Ok(windows_shortcut(
                &self.program,
                &self.daemon_log,
                &self.startup_dir,
            )),
            LoginEntry::TrayStartup => {
                Ok(tray_shortcut(&self.program, &self.store, &self.startup_dir))
            }
            LoginEntry::DaemonUnit
            | LoginEntry::DaemonAgent
            | LoginEntry::TrayAutostart
            | LoginEntry::TrayAgent => {
                anyhow::bail!("{entry:?} is not a login entry of Windows")
            }
        }
    }

    /// The tray's shortcut in the Start menu.
    fn menu_shortcut(&self) -> Shortcut {
        tray_shortcut(&self.program, &self.store, &self.programs_dir)
    }
}

/// Write the entries `plan` writes, then remove the ones it removes, so a
/// failed write leaves the old entry in place.
#[cfg(windows)]
pub(crate) fn apply(plan: &LoginPlan, entries: &WindowsEntries) -> Result<()> {
    for entry in &plan.write {
        super::startup::write_shortcut(&entries.login_shortcut(*entry)?)?;
    }
    for entry in &plan.remove {
        remove_if_present(&entries.login_shortcut(*entry)?.link)?;
    }
    Ok(())
}

/// Write the tray's shortcut in the Start menu.
#[cfg(windows)]
pub(crate) fn install_menu(entries: &WindowsEntries) -> Result<()> {
    super::startup::write_shortcut(&entries.menu_shortcut())
        .context("could not write the tray's shortcut in the Start menu")
}

/// Remove the two tray shortcuts and nothing else.
#[cfg(windows)]
pub(crate) fn uninstall(entries: &WindowsEntries) -> Result<()> {
    remove_if_present(&entries.menu_shortcut().link)?;
    remove_if_present(&entries.login_shortcut(LoginEntry::TrayStartup)?.link)
}

/// Remove `path`; an absent file is the idempotent no-op.
fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other.with_context(|| format!("removing {}", path.display())),
    }
}

#[cfg(test)]
mod tests;
