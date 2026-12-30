//! `ralphy uninstall`: undo `ralphy install` and `ralphy daemon install` on this
//! computer (ADR-0056 §12). It stops the daemon and removes its autostart,
//! removes the installed `ralphy` and its launcher, and takes out the `PATH`
//! change `ralphy install` made. In a terminal it asks whether to delete the
//! store; elsewhere it keeps it unless `--purge` is given. It never touches a
//! project's `.ralphy/` folder or a GitHub label.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Args;

use crate::install::{binary_name, companions, path_record};
use purge::{delete_store, purge_wanted};

mod purge;

#[derive(Args)]
pub(crate) struct UninstallArgs {
    /// Also delete Ralphy's own folder (`~/.ralphy`, or `RALPHY_DAEMON_DIR`):
    /// the daemon settings, its access token, the peers and the logs. It
    /// shows the folder and its size, and asks first. In a terminal the
    /// question is asked without this flag too.
    #[arg(long)]
    purge: bool,

    /// Do not ask before `--purge` deletes the folder.
    #[arg(long)]
    yes: bool,

    /// The folder `ralphy install` put `ralphy` in, when it was not the
    /// default (`~/.cargo/bin` when it exists, otherwise `~/.local/bin`).
    #[arg(long)]
    dir: Option<PathBuf>,

    /// `ralphy host remove --uninstall` on another computer runs this: it fails
    /// before it removes Ralphy when the autostart stays, and no console starts by
    /// itself after a new install.
    #[arg(long, hide = true)]
    for_host_remove: bool,
}

pub(crate) fn run(args: &UninstallArgs) -> Result<()> {
    let store = ralphy_daemon::auth::store_dir()?;
    if cfg!(windows) {
        // Said before the question. ADR-0109 D4 item 3.
        outln!(
            "A Ralphy daemon in WSL that uses this Ralphy to protect its secrets cannot open them \
             at its next start, until you install Ralphy on Windows again and start its daemon."
        );
    }
    // Asked before anything goes: a running ralphy is deleted only after this
    // program ends, and its cleanup stops trying after 30 s.
    let choice = store_choice(args.purge, args.yes, std::io::stdin().is_terminal());
    let store_goes = store_goes(&store, choice)?;
    remove_entries(args.for_host_remove)?;
    stop_daemon(&store)?;
    if args.for_host_remove {
        ralphy_daemon::automatic_start::turn_off_every_console(&store)
            .context("turning off the start of the consoles")?;
    }
    let dir = match &args.dir {
        Some(dir) => dir.clone(),
        None => crate::install::default_bin_dir()?,
    };
    for entry in installed_files(&dir, &store) {
        remove_binary(&entry)?;
    }
    remove_from_path(&store, &dir);
    if store_goes {
        delete_store(&store)?;
    }
    outln!("Project `.ralphy/` folders and GitHub labels were not changed.");
    Ok(())
}

/// `ralphy` and the binaries beside it, in the install folder and in the store.
fn installed_files(dir: &Path, store: &Path) -> Vec<PathBuf> {
    let names: Vec<&str> = std::iter::once(binary_name())
        .chain(companions().iter().copied())
        .collect();
    [dir.to_path_buf(), store.join("bin")]
        .iter()
        .flat_map(|folder| names.iter().map(|name| folder.join(name)))
        .collect()
}

/// What `uninstall` does with Ralphy's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoreChoice {
    Keep,
    /// Show the folder and its size, and ask.
    Ask,
    Delete,
}

/// `--purge --yes` deletes; `--purge`, or a terminal to ask in, asks; else it is kept.
fn store_choice(purge_it: bool, yes: bool, terminal: bool) -> StoreChoice {
    match (purge_it, yes, terminal) {
        (true, true, _) => StoreChoice::Delete,
        (true, false, _) | (false, _, true) => StoreChoice::Ask,
        (false, _, false) => StoreChoice::Keep,
    }
}

/// Whether Ralphy's folder is deleted at the end. It decides and asks, and
/// deletes nothing.
fn store_goes(store: &Path, choice: StoreChoice) -> Result<bool> {
    match choice {
        StoreChoice::Delete => purge_wanted(store, true),
        StoreChoice::Ask => purge_wanted(store, false),
        StoreChoice::Keep => {
            outln!(
                "Kept Ralphy's folder {}. Delete it to remove the daemon settings and logs too.",
                store.display()
            );
            Ok(false)
        }
    }
}

/// An entry that starts Ralphy, which `uninstall` removes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Removal {
    /// The tray's menu and login entries.
    TrayEntries,
    /// Removes the tray's login entry too. First: on Windows a tray removal
    /// that finds the tray's login entry puts the daemon's entry back.
    DaemonAutostart,
}

const REMOVALS: [Removal; 2] = [Removal::DaemonAutostart, Removal::TrayEntries];

impl Removal {
    fn run(self) -> Result<()> {
        match self {
            Removal::TrayEntries => ralphy_daemon::autostart::uninstall_tray(),
            Removal::DaemonAutostart => ralphy_daemon::autostart::uninstall(),
        }
    }

    fn what(self) -> &'static str {
        match self {
            Removal::TrayEntries => "the tray's menu and login entries",
            Removal::DaemonAutostart => "the daemon autostart",
        }
    }
}

/// Remove the autostart and the tray's entries. An entry that stays is a warning,
/// and an error when `strict`.
fn remove_entries(strict: bool) -> Result<()> {
    for removal in REMOVALS {
        match removal.run() {
            Ok(()) => outln!("Removed {}.", removal.what()),
            Err(e) if strict => return Err(e.context(format!("removing {}", removal.what()))),
            Err(e) => eoutln!("warning: could not remove {}: {e:#}", removal.what()),
        }
    }
    Ok(())
}

/// End the tray and the daemon, after [`remove_entries`], so nothing starts the
/// daemon again.
fn stop_daemon(store: &Path) -> Result<()> {
    crate::tray::end_running(store);
    stop_unit();
    if crate::daemon::restart::stop(store)? {
        outln!("Stopped the daemon.");
    }
    Ok(())
}

/// `disable` does not stop a running unit, and a kill would look like a crash
/// to its `Restart=on-failure`, so systemd stops it.
#[cfg(all(unix, not(target_os = "macos")))]
fn stop_unit() {
    let unit = ralphy_daemon::autostart::UNIT_NAME;
    match std::process::Command::new("systemctl")
        .args(["--user", "stop", unit])
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => tracing::debug!(%status, "systemctl --user stop found no running unit"),
        Err(e) => tracing::debug!(error = %e, "systemctl is not available"),
    }
}

/// `launchctl bootout` in the autostart removal already stopped the agent.
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn stop_unit() {}

/// Remove one installed `ralphy` and what `ralphy install` parked beside it.
fn remove_binary(entry: &Path) -> Result<()> {
    let mut removed = false;
    for file in with_parked(entry) {
        if file.symlink_metadata().is_err() {
            continue;
        }
        removed |= remove_file(&file)?;
    }
    if removed {
        outln!("Removed {}.", entry.display());
    }
    Ok(())
}

/// `entry`, then `entry.old` and `entry.old.N`, the names `install` parks a
/// replaced binary under.
fn with_parked(entry: &Path) -> Vec<PathBuf> {
    let mut files = vec![entry.to_path_buf()];
    let Some(name) = entry.file_name().and_then(|n| n.to_str()) else {
        return files;
    };
    let Some(dir) = entry.parent() else {
        return files;
    };
    let Ok(read) = std::fs::read_dir(dir) else {
        return files;
    };
    let mut others: Vec<PathBuf> = read
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| is_parked_name(n, name))
        })
        .collect();
    others.sort();
    files.extend(others);
    files
}

/// A name `install` parks `entry` under. The rule is the one `daemon restart`
/// reads a parked image with.
fn is_parked_name(name: &str, entry: &str) -> bool {
    name != entry && crate::daemon::restart::unparked(name) == entry
}

/// Whether `file` is gone, or goes once this program ends. `false` when it
/// stays, after a warning that says so.
fn remove_file(file: &Path) -> Result<bool> {
    match std::fs::remove_file(file) {
        Ok(()) => Ok(true),
        Err(e) if running_image(&e) => remove_running(file),
        Err(e) => Err(e).with_context(|| format!("removing {}", file.display())),
    }
}

/// Windows refuses to delete a file a process runs from: this program, or a
/// parked image a daemon still runs.
#[cfg(windows)]
fn running_image(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied
}

#[cfg(not(windows))]
fn running_image(_error: &std::io::Error) -> bool {
    false
}

/// A running image can be renamed but not deleted. It moves to the temp
/// folder, out of the folders this command removes, and a detached `cmd`
/// deletes it once this program has ended.
///
/// Measured on Windows 11 (build 26300) on 2026-10-15 with a running copy:
/// `remove_file` fails with access denied, the rename to `%TEMP%` succeeds,
/// and one delayed `del` that runs before the process ends fails too. So `cmd`
/// tries again every second, for up to 30 s; the file was gone about one
/// second after the process ended.
#[cfg(windows)]
fn remove_running(file: &Path) -> Result<bool> {
    use std::os::windows::process::CommandExt;

    let aside = std::env::temp_dir().join(format!(
        "ralphy-removed-{}-{}.exe",
        std::process::id(),
        file.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("ralphy")
    ));
    // A locked file, or a temp folder on another drive, refuses the rename.
    // The file then stays, and the operator is told so.
    if let Err(e) = std::fs::rename(file, &aside) {
        eoutln!(
            "warning: {} is in use and could not be moved ({e}); delete it when nothing runs it",
            file.display()
        );
        return Ok(false);
    }
    let target = aside.display();
    let command = format!(
        "/d /c for /l %i in (1,1,30) do (if exist \"{target}\" \
         (ping -n 2 127.0.0.1 >nul & del /f /q \"{target}\" 2>nul))"
    );
    crate::daemon::restart::spawn_outside_job("the removal of the old ralphy", |flags| {
        std::process::Command::new("cmd")
            .raw_arg(&command)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(with_hidden_console(flags))
            .spawn()
    })
    .with_context(|| format!("starting the removal of {target}"))?;
    Ok(true)
}

/// The flags of a detached process, but with a hidden console: `cmd` with no
/// console gives each `ping` it runs a console window of its own, one a
/// second, while the uninstall waited for an answer (seen on Windows 11 on
/// 2026-12-17).
#[cfg(windows)]
fn with_hidden_console(flags: u32) -> u32 {
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    flags & !DETACHED_PROCESS
}

#[cfg(not(windows))]
fn remove_running(file: &Path) -> Result<bool> {
    anyhow::bail!("{} is in use and cannot be removed", file.display())
}

/// Whether the `PATH` entry of `dir` is one `ralphy install` made. On Unix
/// the removal finds only the marked blocks install wrote; on Windows the
/// user `Path` has no mark, so install's record says it.
fn path_entry_is_ours(store: &Path, dir: &Path) -> bool {
    !cfg!(windows) || path_record::added_by_install(store, dir)
}

fn remove_from_path(store: &Path, dir: &Path) {
    if !path_entry_is_ours(store, dir) {
        outln!(
            "Left {} on your PATH: `ralphy install` did not add it.",
            dir.display()
        );
        return;
    }
    match crate::install::remove_from_user_path(dir) {
        Ok(places) => {
            report_path_removed(&places);
            if let Err(e) = path_record::forget(store) {
                eoutln!("warning: {e:#}");
            }
        }
        Err(e) => eoutln!(
            "warning: could not take {} off your PATH ({e:#}); remove it by hand",
            dir.display()
        ),
    }
}

fn report_path_removed(places: &[String]) {
    if places.is_empty() {
        return;
    }
    outln!("Took ralphy off your PATH in:");
    for place in places {
        outln!("  {place}");
    }
}

#[cfg(test)]
mod tests;
