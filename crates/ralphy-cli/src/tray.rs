//! `ralphy tray`: the tray of this account, given the owner of each fact as a
//! hook. The tray computes no fact itself (ADR-0097 D1, docs/ARCHITECTURE.md §7).
//! `tray install` and `tray uninstall` write and remove its menu and login
//! entries (ADR-0097 D10).

use std::fs::{File, OpenOptions};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use ralphy_daemon::auth;
use ralphy_daemon::autostart::{self, LoginEntry, LoginFacts, LoginPlan, LoginSystem};
use ralphy_daemon::{setup, shutdown_mark};
use ralphy_tray::{Consoles, ExitRequest, Hooks, Options, SessionFacts, Target};

use crate::daemon::confirm::{self, Sessions};
use crate::daemon::{self, describe, restart, setup_link, start, stop};

pub(crate) mod login_choice;
pub(crate) mod presence;

use login_choice::{login_step, LoginChoice, LoginStep};

/// The arguments of `ralphy tray`.
#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct TrayArgs {
    #[command(subcommand)]
    command: Option<TrayCommand>,
    /// Open no ADE window when the daemon answers: a login start, or an update.
    #[arg(long, hide = true)]
    no_window: bool,
}

#[derive(Subcommand)]
enum TrayCommand {
    /// Add Ralphy to the Start menu on Windows, or to the applications menu on
    /// Linux and macOS, and start it when you log in. On Windows and Linux it
    /// needs a desktop session.
    ///
    /// With no option, it follows what you chose before about the login.
    Install {
        /// Start Ralphy when you log in, also when you turned that off before.
        #[arg(long, conflicts_with = "no_login")]
        login: bool,
        /// Do not start Ralphy when you log in.
        #[arg(long)]
        no_login: bool,
    },
    /// Remove the menu entry and the login entry of the tray. Nothing changes
    /// when they are not there.
    Uninstall,
}

/// Run the tray until Quit, or change its entries.
pub(crate) fn run(args: &TrayArgs) -> Result<ExitCode> {
    match args.command {
        None => run_tray(args.no_window).map(|()| ExitCode::SUCCESS),
        Some(TrayCommand::Install { login, no_login }) => {
            let asked = (login || no_login).then_some(login);
            let store = auth::store_dir()?;
            let can_show = autostart::login_system().takes_a_tray(in_desktop_session());
            let installed = install(can_show, asked, &store, &real_entries())?;
            Ok(ExitCode::from(installed.exit_code()))
        }
        Some(TrayCommand::Uninstall) => {
            autostart::uninstall_tray()?;
            login_choice::save(&auth::store_dir()?, LoginChoice::DaemonOnly)?;
            outln!("removed Ralphy from the menu; its icon does not start when you log in");
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_tray(no_window: bool) -> Result<()> {
    let store = auth::store_dir()?;
    let port = daemon::daemon_port(&store);
    let installed = installed_path(&ralphy_proc_util::exe::running_exe()?);
    daemon::init_tracing();
    outlive_a_cancelled_shutdown();
    ralphy_tray::run(
        hooks(store, port, installed),
        Options {
            open_on_start: !no_window,
        },
    )
}

/// Windows ends the tray last, so it can start the daemon again when the user
/// cancels a shutdown (ADR-0097 D5).
fn outlive_a_cancelled_shutdown() {
    #[cfg(windows)]
    {
        use ralphy_proc_util::shutdown_level::{set, ShutdownLevel};

        if let Err(e) = set(ShutdownLevel::Last) {
            tracing::warn!("the tray cannot outlive a cancelled shutdown: {e}");
        }
    }
}

/// A turn of the tray's loop can wait for a slow probe of the daemon.
const EXIT_WAIT: Duration = Duration::from_secs(10);

/// End the running tray for `ralphy uninstall`, which goes on when it cannot.
pub(crate) fn end_running(store: &Path) {
    match ralphy_tray::request_exit(store, EXIT_WAIT) {
        Ok(ExitRequest::NotRunning) => {}
        Ok(ExitRequest::Exited) => outln!("Closed the Ralphy icon."),
        Ok(ExitRequest::StillRunning) => {
            eoutln!("warning: the Ralphy icon still runs; choose Quit in its menu");
        }
        Err(e) => eoutln!("warning: could not close the Ralphy icon: {e:#}"),
    }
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
    /// Remove the login entry.
    no_login: Box<dyn Fn() -> Result<()>>,
}

fn real_entries() -> EntryWriters {
    EntryWriters {
        menu: Box::new(autostart::install_tray_menu),
        login: Box::new(install_tray_login),
        no_login: Box::new(remove_tray_login),
    }
}

const NO_DESKTOP: &str =
    "no desktop session: nothing was installed; run ralphy daemon to start Ralphy";

const LOGIN_ON: &str =
    "Ralphy starts when you log in; to turn this off, run ralphy tray install --no-login";
const LOGIN_OFF: &str = "the Ralphy icon does not start when you log in; \
     to turn this on, run ralphy tray install --login";

/// Write the menu entry, then write, remove or leave the login entry: `asked`
/// is the flag of this install, recorded in `store` as the user's choice. Where
/// no tray can show, write nothing.
fn install(
    can_show: bool,
    asked: Option<bool>,
    store: &Path,
    writers: &EntryWriters,
) -> Result<Installed> {
    if !can_show {
        eoutln!("{NO_DESKTOP}");
        return Ok(Installed::NoDesktop);
    }
    (writers.menu)().context("could not add Ralphy to the menu")?;
    outln!("added Ralphy to the menu");
    let installed = match login_step(asked, login_choice::load(store)?) {
        LoginStep::Write => {
            (writers.login)().context("could not turn on the start at login")?;
            outln!("{LOGIN_ON}");
            Installed::MenuAndLogin
        }
        LoginStep::Remove => {
            (writers.no_login)().context("could not turn off the start at login")?;
            outln!("{LOGIN_OFF}");
            Installed::Menu
        }
        LoginStep::Leave => {
            outln!("{LOGIN_OFF}");
            Installed::Menu
        }
    };
    if let Some(on) = asked {
        record_login(on, store)?;
    }
    Ok(installed)
}

/// Record that the user turned the start at login on or off.
fn record_login(on: bool, store: &Path) -> Result<()> {
    if on {
        return login_choice::save(store, LoginChoice::Tray);
    }
    // `daemon install --no-tray` already says it, and more.
    if login_choice::load(store)? == Some(LoginChoice::DaemonOnly) {
        return Ok(());
    }
    login_choice::save(store, LoginChoice::Off)
}

/// Change the login entry and record it: the "Start at login" item of the menu
/// (ADR-0097 D21).
fn set_login(on: bool, store: &Path, writers: &EntryWriters) -> Result<()> {
    if on {
        (writers.login)()?;
    } else {
        (writers.no_login)()?;
    }
    record_login(on, store)
}

fn tray_starts_at_login() -> Result<bool> {
    let entries = autostart::existing_login_entries()?;
    Ok(entries.into_iter().any(is_tray_entry))
}

/// The tray's own login entry; on Windows it replaces the daemon's (ADR-0097 D14).
fn install_tray_login() -> Result<()> {
    let facts = daemon_login_facts(true, false, autostart::existing_login_entries()?);
    let mut plan = autostart::login_plan(&facts);
    plan.write.retain(|entry| is_tray_entry(*entry));
    autostart::apply_login_plan(&plan)
}

/// Remove the tray's login entry, and put no daemon entry in its place (ADR-0097 D21).
fn remove_tray_login() -> Result<()> {
    let mut remove = autostart::existing_login_entries()?;
    remove.retain(|entry| is_tray_entry(*entry));
    autostart::apply_login_plan(&LoginPlan {
        write: Vec::new(),
        remove,
    })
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

/// Another computer runs `daemon install` over SSH: a person who turned the
/// start at login off did not ask for it again (ADR-0097 D20, D25).
fn keep_turned_off(plan: &mut LoginPlan, desktop: bool, recorded: Option<LoginChoice>) {
    if !desktop && recorded == Some(LoginChoice::Off) {
        plan.write.retain(|entry| !is_tray_entry(*entry));
    }
}

/// Whether the end of an update adds the tray: to a Mac whose daemon starts at
/// login, unless the person turned the tray off or removed it (ADR-0097 D25).
pub(crate) fn belongs_after_update(
    system: LoginSystem,
    daemon_at_login: bool,
    recorded: Option<LoginChoice>,
) -> bool {
    system == LoginSystem::Macos
        && daemon_at_login
        && matches!(recorded, None | Some(LoginChoice::Tray))
}

/// The choice `daemon install` records, if any: `no_tray`, or a tray it put at login.
fn daemon_login_choice(no_tray: bool, plan: &LoginPlan) -> Option<LoginChoice> {
    if no_tray {
        return Some(LoginChoice::DaemonOnly);
    }
    let tray_written = plan.write.iter().any(|entry| is_tray_entry(*entry));
    tray_written.then_some(LoginChoice::Tray)
}

/// Write the login entries of `daemon install`: where a tray can show, the
/// tray's too, unless `no_tray` is asked now or was before (ADR-0097 D12, D20).
pub(crate) fn install_daemon_login(no_tray: bool) -> Result<()> {
    let store = auth::store_dir()?;
    let recorded = login_choice::load(&store)?;
    let no_tray = no_tray || recorded == Some(LoginChoice::DaemonOnly);
    let desktop = in_desktop_session();
    let facts = daemon_login_facts(desktop, no_tray, autostart::existing_login_entries()?);
    let mut plan = daemon_login_plan(&facts);
    keep_turned_off(&mut plan, desktop, recorded);
    autostart::apply_login_plan(&plan)?;
    let Some(choice) = daemon_login_choice(no_tray, &plan) else {
        return Ok(());
    };
    if choice == LoginChoice::Tray {
        outln!("{LOGIN_ON}");
    }
    login_choice::save(&store, choice)
}

/// The owner of each fact the tray reads or changes.
fn hooks(store: PathBuf, port: u16, installed: PathBuf) -> Hooks {
    let (probe_store, consoles_store) = (store.clone(), store.clone());
    let (start_store, stop_store) = (store.clone(), store.clone());
    let mark_store = store.clone();
    let (login_store, writers) = (store.clone(), real_entries());
    let (start_from, target_store) = (installed.clone(), store.clone());
    Hooks {
        answers: Box::new(move || describe::answers(&probe_store, port)),
        ended_by_shutdown: Box::new(move || shutdown_mark::is_set_in(&mark_store)),
        consoles: Box::new(move || open_consoles(confirm::fetch_sessions(&consoles_store, port))),
        start: Box::new(move || start::start_through_owner(&start_from, &start_store)),
        stop: Box::new(move || stop_daemon(&stop_store)),
        starts_at_login: Box::new(tray_starts_at_login),
        set_login: Box::new(move |on| set_login(on, &login_store, &writers)),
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
    spawn_quiet(program, args, None)
        .map(drop)
        .with_context(|| format!("starting {} {}", program.display(), args.join(" ")))
}

/// The same start, with the output of the tray appended to `log`.
pub(crate) fn spawn_logged(program: &Path, args: &[&str], log: &Path) -> Result<()> {
    if let Some(folder) = log.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("creating {}", folder.display()))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .with_context(|| format!("opening {}", log.display()))?;
    spawn_quiet(program, args, Some(&file))
        .map(drop)
        .with_context(|| format!("starting {} {}", program.display(), args.join(" ")))
}

fn quiet_command(program: &Path, args: &[&str], log: Option<&File>) -> std::io::Result<Command> {
    let output = || match log {
        Some(file) => file.try_clone().map(Stdio::from),
        None => Ok(Stdio::null()),
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(output()?)
        .stderr(output()?);
    Ok(command)
}

#[cfg(windows)]
fn spawn_quiet(program: &Path, args: &[&str], log: Option<&File>) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;

    let spawn = |flags: u32| {
        quiet_command(program, args, log)?
            .creation_flags(flags)
            .spawn()
    };
    restart::spawn_outside_job("the tray", spawn)
}

/// Its own process group, so closing the terminal does not end it.
#[cfg(not(windows))]
fn spawn_quiet(program: &Path, args: &[&str], log: Option<&File>) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;

    quiet_command(program, args, log)?.process_group(0).spawn()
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
