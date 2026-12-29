//! The host executor of autostart: the only `#[cfg]`-gated part of the module.

use std::path::{Path, PathBuf};
use std::process::Command as ProcCommand;

use anyhow::{Context, Result};

#[cfg(target_os = "macos")]
use super::launchd_plist;
use super::login_plan::{LoginEntry, LoginPlan, LoginSystem};
use super::tray_entries;
use super::AutostartSpec;
#[cfg(not(windows))]
use super::{render_install, render_query, render_uninstall, Platform};
#[cfg(windows)]
use super::{
    startup, turned_off, windows_shortcut, RUN_SUBKEY, SHORTCUT_NAME, STARTUP_APPROVED_SUBKEY,
    TASK_NAME, TRAY_SHORTCUT_NAME,
};
#[cfg(all(unix, not(target_os = "macos")))]
use super::{systemd_is_enabled, systemd_unit};

/// Whether the daemon's autostart registration currently exists, and on
/// Windows two more facts: the user turned it off in Task Manager, and a
/// registration of an earlier version is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AutostartStatus {
    pub registered: bool,
    pub turned_off: bool,
    pub old_registration: bool,
}

fn home_dir() -> Result<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .context("could not resolve a home directory for daemon autostart")?;
    Ok(PathBuf::from(home))
}

/// `<home>/.ralphy/daemon.log` — where the Windows launcher and launchd append
/// daemon output (the systemd path relies on the journal instead).
fn daemon_log_path() -> Result<PathBuf> {
    Ok(home_dir()?.join(".ralphy").join("daemon.log"))
}

/// `~/.config/systemd/user/ralphy-daemon.service`.
fn unit_path() -> Result<PathBuf> {
    Ok(super::unit_path_in(&home_dir()?))
}

/// `~/Library/LaunchAgents/dev.ralphy.daemon.plist`.
fn launch_agent_path() -> Result<PathBuf> {
    Ok(super::launch_agent_path_in(&home_dir()?))
}

/// The canonicalized absolute path to the running binary, so the registered
/// autostart resolves `ralphy` regardless of the scheduler's stripped PATH.
/// Mirrors `schedule.rs::current_exe`.
fn current_exe() -> Result<PathBuf> {
    ralphy_proc_util::exe::running_exe()
}

/// The uid that owns this process — the launchd `gui/<uid>` domain.
#[cfg(unix)]
#[expect(unsafe_code, reason = "FFI: libc::getuid")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "one signature across systems: the non-unix arm has no uid"
)]
fn current_uid() -> Option<u32> {
    // SAFETY: `getuid` takes no arguments, cannot fail, and touches no memory.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn current_uid() -> Option<u32> {
    None
}

fn build_spec() -> Result<AutostartSpec> {
    // Read here, at install time, from the operator's own shell — the only
    // context that has it. See [`systemd_unit`].
    let path = std::env::var("PATH").ok().filter(|p| !p.is_empty());
    Ok(AutostartSpec {
        program: current_exe()?,
        log_path: daemon_log_path()?,
        wsl_distro: std::env::var("WSL_DISTRO_NAME")
            .ok()
            .filter(|d| !d.is_empty()),
        uid: current_uid(),
        plist_path: launch_agent_path()?,
        // Same reasoning as the distro: the operator's shell is the one place
        // their PATH — `~/.local/bin`, `~/.cargo/bin`, the vendor CLIs — is
        // assembled.
        path,
    })
}

/// Run `argv` (program + args), failing unless it exits `0` — unless
/// `tolerate_missing`, which accepts a non-zero exit too (the idempotent
/// uninstall path, where "already absent" is not an error).
fn run_argv(argv: &[String], tolerate_missing: bool) -> Result<()> {
    let (prog, rest) = argv.split_first().context("empty autostart command")?;
    let mut cmd = ProcCommand::new(prog);
    cmd.args(rest);
    crate::child_env::remove_secrets(&mut cmd);
    let status = cmd.status().with_context(|| format!("running {prog}"))?;
    if !status.success() && !tolerate_missing {
        anyhow::bail!("{prog} exited with {status}");
    }
    Ok(())
}

/// Run `argv` and report only whether it exited `0` — the shape the Windows
/// and launchd status probes use, because neither tool's text is a contract.
fn argv_succeeds(argv: &[String]) -> Result<bool> {
    let (prog, rest) = argv.split_first().context("empty autostart command")?;
    let mut cmd = ProcCommand::new(prog);
    cmd.args(rest);
    crate::child_env::remove_secrets(&mut cmd);
    let out = cmd.output().with_context(|| format!("running {prog}"))?;
    Ok(out.status.success())
}

/// Write `body` to `path`, creating the parent directory first.
fn write_registration(path: &Path, body: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, body).with_context(|| format!("writing {}", path.display()))
}

/// Remove `path` if it exists; an absent file is the idempotent no-op.
fn remove_registration(path: &Path) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(())
}

/// Give an installed systemd unit of an earlier version the lines it lacks,
/// and have systemd read it. No unit is installed when there is none.
pub fn refresh_unit() -> Result<()> {
    let path = unit_path()?;
    if !path.is_file() {
        return Ok(());
    }
    let unit =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let Some(unit) = super::with_kill_mode(&unit) else {
        return Ok(());
    };
    write_registration(&path, &unit)?;
    run_argv(&daemon_reload_argv(), false)
}

fn daemon_reload_argv() -> Vec<String> {
    ["systemctl", "--user", "daemon-reload"]
        .map(str::to_owned)
        .to_vec()
}

/// Write the Startup shortcut and delete the `Run` value of an earlier
/// version, so an upgraded machine does not start the daemon twice.
#[cfg(windows)]
pub fn install() -> Result<()> {
    let spec = build_spec()?;
    let shortcut = windows_shortcut(&spec.program, &spec.log_path, &startup::startup_dir()?);
    anyhow::ensure!(
        shortcut.target.is_file(),
        "{}",
        missing_launcher_message(&shortcut.target)
    );
    startup::write_shortcut(&shortcut)
        .context("could not write the daemon's shortcut in the Startup folder")?;
    startup::delete_value(RUN_SUBKEY, TASK_NAME)?;
    Ok(())
}

/// The error for a launcher that is not beside `ralphy`: where it should be,
/// why it may be gone, and the command that puts it back.
#[cfg(windows)]
fn missing_launcher_message(launcher: &Path) -> String {
    format!(
        "{} is missing; an antivirus may have removed it. Install Ralphy again: \
         irm https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.ps1 \
         | iex",
        launcher.display()
    )
}

/// Delete the Startup shortcuts that start the daemon, the tray's too since
/// the tray starts the daemon (ADR-0097 D14), and the `Run` value of an
/// earlier version; any one already gone is the idempotent no-op.
#[cfg(windows)]
pub fn uninstall() -> Result<()> {
    let dir = startup::startup_dir()?;
    remove_registration(&dir.join(SHORTCUT_NAME))?;
    remove_registration(&dir.join(TRAY_SHORTCUT_NAME))?;
    startup::delete_value(RUN_SUBKEY, TASK_NAME)?;
    Ok(())
}

/// The daemon is registered when the daemon's or the tray's Startup shortcut
/// exists: only one of them stays (ADR-0097 D14).
#[cfg(windows)]
pub fn status() -> Result<AutostartStatus> {
    let dir = startup::startup_dir()?;
    let name = [SHORTCUT_NAME, TRAY_SHORTCUT_NAME]
        .into_iter()
        .find(|name| dir.join(name).is_file());
    let approved = startup::read_value(STARTUP_APPROVED_SUBKEY, name.unwrap_or(SHORTCUT_NAME))?;
    Ok(AutostartStatus {
        registered: name.is_some(),
        turned_off: turned_off(approved.as_deref()),
        old_registration: startup::read_value(RUN_SUBKEY, TASK_NAME)?.is_some(),
    })
}

#[cfg(windows)]
fn windows_entries() -> Result<tray_entries::WindowsEntries> {
    Ok(tray_entries::WindowsEntries {
        program: current_exe()?,
        store: crate::auth::store_dir()?,
        daemon_log: daemon_log_path()?,
        programs_dir: startup::programs_dir()?,
        startup_dir: startup::startup_dir()?,
    })
}

/// The login entries on disk that a plan may remove.
#[cfg(windows)]
pub fn existing_login_entries() -> Result<Vec<LoginEntry>> {
    let dir = startup::startup_dir()?;
    let named = [
        (LoginEntry::DaemonStartup, SHORTCUT_NAME),
        (LoginEntry::TrayStartup, TRAY_SHORTCUT_NAME),
    ];
    Ok(named
        .into_iter()
        .filter(|(_, name)| dir.join(name).is_file())
        .map(|(entry, _)| entry)
        .collect())
}

/// Write and remove the Startup shortcuts of `plan`, then delete the `Run`
/// value of an earlier version.
#[cfg(windows)]
pub fn apply_login_plan(plan: &LoginPlan) -> Result<()> {
    let entries = windows_entries()?;
    let launcher = windows_shortcut(&entries.program, &entries.daemon_log, &entries.startup_dir);
    anyhow::ensure!(
        plan.write.is_empty() || launcher.target.is_file(),
        "{}",
        missing_launcher_message(&launcher.target)
    );
    tray_entries::apply(plan, &entries)
        .context("could not write the login entries in the Startup folder")?;
    startup::delete_value(RUN_SUBKEY, TASK_NAME)?;
    Ok(())
}

/// Write the tray's shortcut in the Start menu.
#[cfg(windows)]
pub fn install_tray_menu() -> Result<()> {
    tray_entries::install_menu(&windows_entries()?)
}

/// Remove the tray's shortcuts. When the tray started at login, the daemon's
/// Startup shortcut comes back, so the daemon still starts (ADR-0097 D14).
#[cfg(windows)]
pub fn uninstall_tray() -> Result<()> {
    let tray_at_login = existing_login_entries()?.contains(&LoginEntry::TrayStartup);
    tray_entries::uninstall(&windows_entries()?)?;
    if tray_at_login {
        install()?;
    }
    Ok(())
}

/// The system whose login entries this build writes.
pub fn login_system() -> LoginSystem {
    if cfg!(windows) {
        LoginSystem::Windows
    } else if cfg!(target_os = "macos") {
        LoginSystem::Macos
    } else {
        LoginSystem::Linux
    }
}

/// Whether `install` must load the launchd agent again. A loaded agent whose
/// plist did not change is left alone: `bootstrap` runs it at once
/// (`RunAtLoad`), so a reload would start a daemon the operator stopped on
/// purpose, and a second install only writes the registration (ADR-0056 §12).
pub fn launchd_reload_needed(on_disk: Option<&str>, wanted: &str, loaded: bool) -> bool {
    !(loaded && on_disk == Some(wanted))
}

/// Unload the agent; one that is not loaded is the idempotent no-op.
#[cfg(target_os = "macos")]
fn unload(spec: &AutostartSpec) -> Result<()> {
    run_argv(&render_uninstall(Platform::Launchd, spec), true)?;
    let query = render_query(Platform::Launchd, spec);
    super::unload::wait_until_gone(super::unload::LIMIT, || argv_succeeds(&query))
}

#[cfg(target_os = "macos")]
pub fn install() -> Result<()> {
    let spec = build_spec()?;
    let plist = launchd_plist(&spec);
    let on_disk = std::fs::read_to_string(&spec.plist_path).ok();
    let loaded = argv_succeeds(&render_query(Platform::Launchd, &spec))?;
    if !launchd_reload_needed(on_disk.as_deref(), &plist, loaded) {
        return Ok(());
    }
    write_registration(&spec.plist_path, &plist)?;
    // launchd opens `StandardOutPath` itself and does not create its parent;
    // on a fresh account `~/.ralphy` may not exist yet and the agent would
    // fail to spawn with nothing logged anywhere.
    if let Some(parent) = spec.log_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    // `bootstrap` refuses a label that is already loaded, so a re-install
    // would fail where the Windows shortcut and `systemctl enable` are
    // idempotent. Unload first: the plist on disk is fresh, and what comes
    // back up is what it describes.
    unload(&spec)?;
    run_argv(&render_install(Platform::Launchd, &spec), false).with_context(|| {
        format!(
            "could not register daemon autostart (bootstrapping {} into gui/{})",
            spec.plist_path.display(),
            spec.uid.map(|u| u.to_string()).unwrap_or_default()
        )
    })
}

#[cfg(target_os = "macos")]
pub fn uninstall() -> Result<()> {
    let spec = build_spec()?;
    unload(&spec)?;
    remove_registration(&spec.plist_path)?;
    // The tray starts the daemon, so its agent goes too (ADR-0097 D14).
    macos_entries()?.uninstall_login()
}

#[cfg(target_os = "macos")]
pub fn status() -> Result<AutostartStatus> {
    // `launchctl print` exit code only (0 = loaded) — same discipline as
    // `reg query`; its text is verbose and not a contract.
    Ok(AutostartStatus {
        registered: argv_succeeds(&render_query(Platform::Launchd, &build_spec()?))?,
        ..AutostartStatus::default()
    })
}

#[cfg(target_os = "macos")]
fn macos_entries() -> Result<tray_entries::MacosEntries> {
    let home = home_dir()?;
    Ok(tray_entries::MacosEntries {
        program: current_exe()?,
        bundle: super::bundle::bundle_path_in(&home),
        launch_agents_dir: home.join("Library").join("LaunchAgents"),
    })
}

/// The tray's login agent, when it is on disk: the one entry a plan may remove.
#[cfg(target_os = "macos")]
pub fn existing_login_entries() -> Result<Vec<LoginEntry>> {
    let agent = macos_entries()?
        .launch_agents_dir
        .join(format!("{}.plist", super::bundle::TRAY_AGENT_LABEL));
    Ok(agent
        .is_file()
        .then_some(LoginEntry::TrayAgent)
        .into_iter()
        .collect())
}

/// Register the daemon's agent when `plan` writes it, then the tray's agent,
/// which loads at the next login.
#[cfg(target_os = "macos")]
pub fn apply_login_plan(plan: &LoginPlan) -> Result<()> {
    if plan.write.contains(&LoginEntry::DaemonAgent) {
        install()?;
    }
    macos_entries()?.apply(plan)
}

/// Write the `Ralphy.app` bundle.
#[cfg(target_os = "macos")]
pub fn install_tray_menu() -> Result<()> {
    macos_entries()?.install_menu()
}

/// Remove the bundle and the tray's agent.
#[cfg(target_os = "macos")]
pub fn uninstall_tray() -> Result<()> {
    macos_entries()?.uninstall()
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn install() -> Result<()> {
    let spec = build_spec()?;
    write_registration(&unit_path()?, &systemd_unit(&spec))?;
    // systemd reads a changed unit only after a reload. Whether `enable`
    // reloads when the unit is already enabled is not measured, and a
    // `daemon restart` right after a reinstall must start the new `ExecStart`
    // (ADR-0067 amendment D8), so the reload is explicit.
    run_argv(&daemon_reload_argv(), false)?;
    run_argv(&render_install(Platform::Systemd, &spec), false)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn uninstall() -> Result<()> {
    // Tolerate "unit not found" so a second uninstall is a clean no-op.
    run_argv(&render_uninstall(Platform::Systemd, &build_spec()?), true)?;
    remove_registration(&unit_path()?)?;
    // The tray starts the daemon, so its autostart entry goes too (ADR-0097 D14).
    linux_entries()?.uninstall_login()
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn status() -> Result<AutostartStatus> {
    let argv = render_query(Platform::Systemd, &build_spec()?);
    let (prog, rest) = argv.split_first().context("empty autostart command")?;
    let mut cmd = ProcCommand::new(prog);
    cmd.args(rest);
    crate::child_env::remove_secrets(&mut cmd);
    let out = cmd.output().with_context(|| format!("running {prog}"))?;
    Ok(AutostartStatus {
        registered: systemd_is_enabled(&String::from_utf8_lossy(&out.stdout)),
        ..AutostartStatus::default()
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_entries() -> Result<tray_entries::LinuxEntries> {
    let home = home_dir()?;
    let xdg = |name: &str| std::env::var_os(name).map(PathBuf::from);
    Ok(tray_entries::LinuxEntries {
        program: current_exe()?,
        icon: None,
        menu_file: tray_entries::menu_entry_path(&home, xdg("XDG_DATA_HOME").as_deref()),
        autostart_file: tray_entries::autostart_entry_path(
            &home,
            xdg("XDG_CONFIG_HOME").as_deref(),
        ),
    })
}

/// The tray's autostart entry, when it is on disk: the one entry a plan may remove.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn existing_login_entries() -> Result<Vec<LoginEntry>> {
    Ok(linux_entries()?
        .autostart_file
        .is_file()
        .then_some(LoginEntry::TrayAutostart)
        .into_iter()
        .collect())
}

/// Register the daemon's unit when `plan` writes it, then the tray's autostart entry.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn apply_login_plan(plan: &LoginPlan) -> Result<()> {
    if plan.write.contains(&LoginEntry::DaemonUnit) {
        install()?;
    }
    linux_entries()?.apply(plan)
}

/// Write the tray's desktop file in the applications menu.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn install_tray_menu() -> Result<()> {
    linux_entries()?.install_menu()
}

/// Remove the desktop file and the tray's autostart entry.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn uninstall_tray() -> Result<()> {
    linux_entries()?.uninstall()
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    #[test]
    fn the_missing_launcher_error_names_the_path_and_the_repair() {
        let message = super::missing_launcher_message(std::path::Path::new(r"C:\bin\ralphyw.exe"));
        assert!(
            message.starts_with(r"C:\bin\ralphyw.exe is missing"),
            "{message}"
        );
        assert!(message.contains("install.ps1 | iex"), "{message}");
    }
}
