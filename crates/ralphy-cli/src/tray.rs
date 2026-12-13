//! `ralphy tray`: the tray of this account, given the owner of each fact as a
//! hook. The tray computes no fact itself (ADR-0097 D1, docs/ARCHITECTURE.md §7).
//! `tray install` and `tray uninstall` write and remove its menu and login
//! entries (ADR-0097 D10).

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use ralphy_daemon::auth;
use ralphy_daemon::autostart::{self, LoginEntry, LoginFacts, LoginPlan};
use ralphy_daemon::setup;
use ralphy_tray::{Consoles, Hooks, Options, SessionFacts, Target};

use crate::daemon::confirm::{self, Sessions};
use crate::daemon::{self, describe, restart, setup_link, start, stop};

/// The arguments of `ralphy tray`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct TrayArgs {
    #[command(subcommand)]
    command: Option<TrayCommand>,
    /// Open no ADE window when the daemon answers: the tray an update starts again.
    #[arg(long, hide = true)]
    no_window: bool,
}

#[derive(Subcommand)]
enum TrayCommand {
    /// Add Ralphy to the Start menu on Windows, or to the applications menu on
    /// Linux and macOS. It needs a desktop session.
    Install {
        /// Also start the tray when you log in.
        #[arg(long)]
        login: bool,
    },
    /// Remove the menu entry and the login entry of the tray. Nothing changes
    /// when they are not there.
    Uninstall,
}

/// Run the tray until Quit, or change its entries.
pub(crate) fn run(args: &TrayArgs) -> Result<ExitCode> {
    match args.command {
        None => run_tray(args.no_window).map(|()| ExitCode::SUCCESS),
        Some(TrayCommand::Install { login }) => {
            let installed = install(in_desktop_session(), login, &real_entries())?;
            Ok(ExitCode::from(installed.exit_code()))
        }
        Some(TrayCommand::Uninstall) => {
            autostart::uninstall_tray()?;
            outln!("removed the menu entry and the login entry of the tray");
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_tray(no_window: bool) -> Result<()> {
    let store = auth::store_dir()?;
    let port = daemon::daemon_port(&store);
    let installed = installed_path(&ralphy_proc_util::exe::running_exe()?);
    daemon::init_tracing();
    ralphy_tray::run(
        hooks(store, port, installed),
        Options {
            open_on_start: !no_window,
        },
    )
}

/// Whether this session can show a tray: the test of ADR-0097 D9.
pub(crate) fn in_desktop_session() -> bool {
    ralphy_tray::desktop_session(&SessionFacts::from_env()).is_ok()
}

/// What `tray install` did.
#[derive(Debug, PartialEq, Eq)]
enum Installed {
    Menu,
    MenuAndLogin,
    NoDesktop,
}

impl Installed {
    fn exit_code(&self) -> u8 {
        match self {
            Installed::Menu | Installed::MenuAndLogin => 0,
            Installed::NoDesktop => 2,
        }
    }
}

/// The writers of the tray's entries, as hooks so a test writes none.
struct EntryWriters {
    menu: Box<dyn Fn() -> Result<()>>,
    login: Box<dyn Fn() -> Result<()>>,
}

fn real_entries() -> EntryWriters {
    EntryWriters {
        menu: Box::new(autostart::install_tray_menu),
        login: Box::new(install_tray_login),
    }
}

const NO_DESKTOP: &str =
    "no desktop session: nothing was installed; run ralphy daemon to start Ralphy";

/// Write the menu entry and, with `login`, the login entry; with no desktop
/// session, write nothing.
fn install(desktop_session: bool, login: bool, writers: &EntryWriters) -> Result<Installed> {
    if !desktop_session {
        eoutln!("{NO_DESKTOP}");
        return Ok(Installed::NoDesktop);
    }
    (writers.menu)().context("could not write the menu entry of the tray")?;
    outln!("added Ralphy to the menu");
    if !login {
        return Ok(Installed::Menu);
    }
    (writers.login)().context("could not write the login entry of the tray")?;
    outln!("the tray starts when you log in");
    Ok(Installed::MenuAndLogin)
}

/// The tray's own login entry; on Windows it replaces the daemon's (ADR-0097 D14).
fn install_tray_login() -> Result<()> {
    let facts = daemon_login_facts(true, false, autostart::existing_login_entries()?);
    let mut plan = autostart::login_plan(&facts);
    plan.write.retain(|entry| is_tray_entry(*entry));
    autostart::apply_login_plan(&plan)
}

fn is_tray_entry(entry: LoginEntry) -> bool {
    match entry {
        LoginEntry::TrayStartup | LoginEntry::TrayAutostart | LoginEntry::TrayAgent => true,
        LoginEntry::DaemonStartup | LoginEntry::DaemonUnit | LoginEntry::DaemonAgent => false,
    }
}

/// The facts `daemon install` plans its login entries from.
fn daemon_login_facts(
    desktop_session: bool,
    no_tray: bool,
    existing: Vec<LoginEntry>,
) -> LoginFacts {
    LoginFacts {
        system: autostart::login_system(),
        desktop_session,
        no_tray,
        existing,
    }
}

/// The login plan of `daemon install`. `--no-tray` also removes a tray login
/// entry an earlier install left, with or without a desktop session.
fn daemon_login_plan(facts: &LoginFacts) -> LoginPlan {
    let mut plan = autostart::login_plan(facts);
    if facts.no_tray {
        let left = facts
            .existing
            .iter()
            .copied()
            .filter(|entry| is_tray_entry(*entry));
        for entry in left {
            if !plan.remove.contains(&entry) {
                plan.remove.push(entry);
            }
        }
    }
    plan
}

/// Write the login entries of `daemon install`: in a desktop session the
/// tray's too, unless `no_tray` (ADR-0097 D12).
pub(crate) fn install_daemon_login(no_tray: bool) -> Result<()> {
    let facts = daemon_login_facts(
        in_desktop_session(),
        no_tray,
        autostart::existing_login_entries()?,
    );
    let plan = daemon_login_plan(&facts);
    autostart::apply_login_plan(&plan)?;
    if plan.write.iter().any(|entry| is_tray_entry(*entry)) {
        outln!("the tray starts when you log in");
    }
    Ok(())
}

/// The owner of each fact the tray reads or changes.
fn hooks(store: PathBuf, port: u16, installed: PathBuf) -> Hooks {
    let (probe_store, consoles_store) = (store.clone(), store.clone());
    let (start_store, stop_store) = (store.clone(), store.clone());
    let (start_from, target_store) = (installed.clone(), store.clone());
    Hooks {
        answers: Box::new(move || describe::answers(&probe_store, port)),
        consoles: Box::new(move || open_consoles(confirm::fetch_sessions(&consoles_store, port))),
        start: Box::new(move || start::start_through_owner(&start_from, &start_store)),
        stop: Box::new(move || stop_daemon(&stop_store)),
        first_target: Box::new(move || first_target(&target_store, port)),
        url: daemon::ade_address(port),
        store,
        installed,
        spawn_detached: Box::new(spawn_tray),
    }
}

/// While the first-run setup is pending, the owner-only page that moves the
/// browser to its link: the link holds the code, so no command line may
/// (ADR-0102 D4). Else the ADE address.
fn first_target(store: &Path, port: u16) -> Result<Target> {
    let address = Target::Address(daemon::ade_address(port));
    if setup::read_state(store)?.is_done() {
        return Ok(address);
    }
    let Some(code) = setup::read_code(store)? else {
        return Ok(address);
    };
    let link = setup_link::link(IpAddr::V4(Ipv4Addr::LOCALHOST), port, &code);
    Ok(Target::Page(setup::write_link_page(store, &link)?))
}

/// Start a tray with no console and outside the job of this one, as the daemon starts.
fn spawn_tray(program: &Path, args: &[&str]) -> Result<()> {
    spawn_quiet(program, args)
        .map(drop)
        .with_context(|| format!("starting {} {}", program.display(), args.join(" ")))
}

fn quiet_command(program: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(windows)]
fn spawn_quiet(program: &Path, args: &[&str]) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;

    let spawn = |flags: u32| quiet_command(program, args).creation_flags(flags).spawn();
    restart::spawn_outside_job("the tray", spawn)
}

#[cfg(not(windows))]
fn spawn_quiet(program: &Path, args: &[&str]) -> std::io::Result<Child> {
    quiet_command(program, args).spawn()
}

/// The program the daemon starts from: the running one, or the installed file
/// when an update parked the running one as `.old` (ADR-0097 D16).
fn installed_path(running: &Path) -> PathBuf {
    match running.file_name() {
        Some(name) => running.with_file_name(restart::unparked(&name.to_string_lossy())),
        None => running.to_owned(),
    }
}

/// The consoles a stop would close, from the session list `daemon stop` reads.
fn open_consoles(sessions: Sessions) -> Consoles {
    match sessions {
        Sessions::NoDaemon | Sessions::None => Consoles::None,
        Sessions::Open(open) if open.is_empty() => Consoles::None,
        Sessions::Open(open) => Consoles::Open(open.len()),
        Sessions::Unknown => Consoles::Unknown,
    }
}

/// Stop the daemon through its owner. The tray asked before consoles close.
fn stop_daemon(store: &Path) -> Result<()> {
    let stopped = stop::stop_through_owner(store)?;
    tracing::info!(?stopped, "the tray stopped the daemon");
    Ok(())
}

#[cfg(test)]
mod tests;
