//! The tray's menu and login entries, and a login plan applied to them
//! (ADR-0097 D10, D12, D14). Each folder is passed in, so a test uses its own.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::bundle::{
    autostart_file, desktop_file, info_plist, launcher_script, tray_agent_plist,
    AUTOSTART_FILE_NAME, BUNDLE_EXECUTABLE, DESKTOP_FILE_NAME, NO_WINDOW, TRAY_AGENT_LABEL,
};
use super::login_plan::{LoginEntry, LoginPlan};
use super::{launcher_shortcut, windows_shortcut, Shortcut};

/// The file name of the tray's shortcut, in the Start menu and in the Startup folder.
pub const TRAY_SHORTCUT_NAME: &str = "Ralphy.lnk";

/// The file in the store that the tray's output is appended to.
pub const TRAY_LOG_NAME: &str = "tray.log";

/// The shortcut in `dir` that opens `ralphy tray` through the launcher beside
/// `program`, its output appended to `tray.log` in `store`.
pub fn tray_shortcut(program: &Path, store: &Path, dir: &Path) -> Shortcut {
    shortcut_with(program, store, dir, "tray")
}

/// The same shortcut for the Startup folder: the tray opens no window at login
/// (ADR-0097 D22).
fn tray_login_shortcut(program: &Path, store: &Path, dir: &Path) -> Shortcut {
    shortcut_with(program, store, dir, &format!("tray {NO_WINDOW}"))
}

fn shortcut_with(program: &Path, store: &Path, dir: &Path, command: &str) -> Shortcut {
    let log = store.join(TRAY_LOG_NAME);
    // A Windows path cannot hold a double quote, so quoting is enough.
    let arguments = format!("--log \"{}\" {command}", log.display());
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
            LoginEntry::TrayStartup => Ok(tray_login_shortcut(
                &self.program,
                &self.store,
                &self.startup_dir,
            )),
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

/// An XDG base folder from its variable, or `fallback` under `home`; the spec
/// ignores a relative value.
fn xdg_dir(value: Option<&Path>, home: &Path, fallback: &[&str]) -> PathBuf {
    match value.filter(|dir| dir.is_absolute()) {
        Some(dir) => dir.to_path_buf(),
        None => fallback
            .iter()
            .fold(home.to_path_buf(), |dir, part| dir.join(part)),
    }
}

/// Where the tray's XDG autostart entry goes, from `XDG_CONFIG_HOME` or `home`.
pub(crate) fn autostart_entry_path(home: &Path, xdg_config_home: Option<&Path>) -> PathBuf {
    xdg_dir(xdg_config_home, home, &[".config"])
        .join("autostart")
        .join(AUTOSTART_FILE_NAME)
}

/// Where the tray's desktop file goes, from `XDG_DATA_HOME` or `home`.
pub(crate) fn menu_entry_path(home: &Path, xdg_data_home: Option<&Path>) -> PathBuf {
    xdg_dir(xdg_data_home, home, &[".local", "share"])
        .join("applications")
        .join(DESKTOP_FILE_NAME)
}

/// What the Linux entries open and the files they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinuxEntries {
    /// The installed `ralphy`.
    pub(crate) program: PathBuf,
    /// The store copy of the icon, when there is one.
    pub(crate) icon: Option<PathBuf>,
    /// From [`menu_entry_path`].
    pub(crate) menu_file: PathBuf,
    /// From [`autostart_entry_path`].
    pub(crate) autostart_file: PathBuf,
}

impl LinuxEntries {
    /// Write the entries `plan` writes, then remove the ones it removes. The
    /// daemon's unit is the executor's, which enables it with `systemctl`.
    pub(crate) fn apply(&self, plan: &LoginPlan) -> Result<()> {
        for entry in &plan.write {
            if Self::tray_entry(*entry)? {
                let text = autostart_file(&self.program, self.icon.as_deref());
                write_file(&self.autostart_file, &text)?;
            }
        }
        for entry in &plan.remove {
            if Self::tray_entry(*entry)? {
                remove_if_present(&self.autostart_file)?;
            }
        }
        Ok(())
    }

    /// Whether `entry` is the tray's autostart entry; another system's entry is an error.
    fn tray_entry(entry: LoginEntry) -> Result<bool> {
        match entry {
            LoginEntry::TrayAutostart => Ok(true),
            LoginEntry::DaemonUnit => Ok(false),
            LoginEntry::DaemonStartup
            | LoginEntry::TrayStartup
            | LoginEntry::DaemonAgent
            | LoginEntry::TrayAgent => anyhow::bail!("{entry:?} is not a login entry of Linux"),
        }
    }

    /// Write the tray's desktop file in the applications menu.
    pub(crate) fn install_menu(&self) -> Result<()> {
        let text = desktop_file(&self.program, self.icon.as_deref());
        write_file(&self.menu_file, &text)
    }

    /// Remove the desktop file and the autostart entry, and nothing else.
    pub(crate) fn uninstall(&self) -> Result<()> {
        remove_if_present(&self.menu_file)?;
        self.uninstall_login()
    }

    /// Remove the autostart entry: the tray starts the daemon (ADR-0097 D14).
    pub(crate) fn uninstall_login(&self) -> Result<()> {
        remove_if_present(&self.autostart_file)
    }
}

/// What the macOS entries open and where they go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MacosEntries {
    /// The installed `ralphy`.
    pub(crate) program: PathBuf,
    /// From [`super::bundle::bundle_path_in`].
    pub(crate) bundle: PathBuf,
    /// `~/Library/LaunchAgents`, beside the daemon's agent.
    pub(crate) launch_agents_dir: PathBuf,
}

impl MacosEntries {
    fn agent_file(&self) -> PathBuf {
        self.launch_agents_dir
            .join(format!("{TRAY_AGENT_LABEL}.plist"))
    }

    /// Write the entries `plan` writes, then remove the ones it removes. The
    /// daemon's agent is the executor's, which loads it with `launchctl`; the
    /// tray's agent loads at the next login, and opens the app bundle.
    pub(crate) fn apply(&self, plan: &LoginPlan) -> Result<()> {
        for entry in &plan.write {
            if Self::tray_entry(*entry)? {
                if !self.bundle.is_dir() {
                    self.install_menu()?;
                }
                write_file(&self.agent_file(), &tray_agent_plist(&self.bundle))?;
            }
        }
        for entry in &plan.remove {
            if Self::tray_entry(*entry)? {
                remove_if_present(&self.agent_file())?;
            }
        }
        Ok(())
    }

    /// Whether `entry` is the tray's agent; another system's entry is an error.
    fn tray_entry(entry: LoginEntry) -> Result<bool> {
        match entry {
            LoginEntry::TrayAgent => Ok(true),
            LoginEntry::DaemonAgent => Ok(false),
            LoginEntry::DaemonStartup
            | LoginEntry::TrayStartup
            | LoginEntry::DaemonUnit
            | LoginEntry::TrayAutostart => anyhow::bail!("{entry:?} is not a login entry of macOS"),
        }
    }

    /// Write the app bundle: its `Info.plist` and its executable script.
    pub(crate) fn install_menu(&self) -> Result<()> {
        let contents = self.bundle.join("Contents");
        write_file(&contents.join("Info.plist"), &info_plist())?;
        let script = contents.join("MacOS").join(BUNDLE_EXECUTABLE);
        write_file(&script, &launcher_script(&self.program))?;
        #[cfg(unix)]
        make_executable(&script)?;
        Ok(())
    }

    /// Remove the app bundle and the tray's agent, and nothing else.
    pub(crate) fn uninstall(&self) -> Result<()> {
        match std::fs::remove_dir_all(&self.bundle) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            other => other.with_context(|| format!("removing {}", self.bundle.display()))?,
        }
        self.uninstall_login()
    }

    /// Remove the tray's agent: the tray starts the daemon (ADR-0097 D14).
    pub(crate) fn uninstall_login(&self) -> Result<()> {
        remove_if_present(&self.agent_file())
    }
}

/// Write `text` to `path`, with its parent folders.
fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

/// Mode 0755, so launchd can run the bundle's script.
#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("making {} executable", path.display()))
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
