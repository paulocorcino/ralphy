//! `ralphy daemon install`: register the autostart and, on the first
//! registration only, start the daemon (ADR-0056 §12). A machine that ran the
//! install expects a daemon now, not after the next logon; a machine that was
//! already registered keeps the daemon it has.

use std::io::Write;
use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_daemon::autostart;
use ralphy_tray::Target;

mod install_port;
mod open_link;
mod public_name;

use public_name::Change;

const START_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

/// What `daemon install` does after it writes the registration.
#[derive(Debug, PartialEq, Eq)]
enum AfterRegistration {
    /// The registration existed before: only the registration was written.
    AlreadyRegistered,
    /// A daemon answers already, so starting a second one would fail on its port.
    AlreadyRunning,
    /// An elevated Windows shell: a daemon started from it would run as
    /// administrator. The `Run` value starts it at the next sign-in instead.
    NotAsAdministrator,
    /// The first registration and no daemon: start one.
    Start,
}

fn after_registration(
    was_registered: bool,
    answers: bool,
    windows_elevated: bool,
) -> AfterRegistration {
    if was_registered {
        AfterRegistration::AlreadyRegistered
    } else if answers {
        AfterRegistration::AlreadyRunning
    } else if windows_elevated {
        AfterRegistration::NotAsAdministrator
    } else {
        AfterRegistration::Start
    }
}

/// Read the registration, write it, then decide. The read comes first: read
/// after the write, every install would look like a second one.
fn register(
    was_registered: impl FnOnce() -> Result<bool>,
    write: impl FnOnce() -> Result<()>,
    answers: impl FnOnce() -> bool,
    windows_elevated: bool,
) -> Result<AfterRegistration> {
    let was_registered = was_registered()?;
    write()?;
    Ok(after_registration(
        was_registered,
        answers(),
        windows_elevated,
    ))
}

/// Only Windows refuses to start from an elevated shell: root on Linux runs
/// `daemon install` over ssh for `host add`, and starts the daemon as before.
fn blocks_an_elevated_start(on_windows: bool, elevated: bool) -> bool {
    on_windows && elevated
}

pub(crate) fn install(no_tray: bool, names: &[String], remove_names: bool) -> Result<()> {
    crate::install::warn_if_elevated();
    let store = ralphy_daemon::auth::store_dir()?;
    let port = install_port::settle_port(
        &store,
        install_port::port_answers,
        install_port::own_daemon_answers,
    )?;
    let renamed = public_name::settle(&store, &Change::from_flags(names, remove_names))?;
    let runs_already = install_port::own_daemon_answers(&store, port);
    let facts = super::shared_host::host_facts(&store, port, install_port::port_answers);
    let posture = install_port::settle_posture(&store, &facts, port)?;
    let elevated =
        blocks_an_elevated_start(cfg!(windows), ralphy_proc_util::elevated::runs_elevated());
    let register_now = || {
        register(
            || {
                Ok(autostart::status()
                    .context("reading the daemon autostart registration")?
                    .registered)
            },
            || crate::tray::install_daemon_login(no_tray),
            || super::describe::answers(&store, port),
            elevated,
        )
    };
    install_with(
        &posture,
        register_now,
        || start_and_wait(&store, port),
        |out| {
            let bind = super::locate::listen_bind(None, &store.join("daemon.toml"))?;
            let facts = open_link::Facts::from_process();
            show_link(&store, (bind, port), &facts, ralphy_tray::open_once, out)
        },
        &mut std::io::stdout(),
    )?;
    if renamed && runs_already {
        outln!("the public names changed: run `ralphy daemon restart` to apply them");
    }
    Ok(())
}

/// The link step of the install. The browser gets the owner-only page through
/// the tray's browser code, the one opener of Ralphy, never the link itself.
fn show_link(
    store: &Path,
    address: (IpAddr, u16),
    facts: &open_link::Facts,
    launch: impl FnOnce(&Target, &Path) -> Result<()>,
    out: &mut dyn Write,
) -> Result<()> {
    let open = |page: &Path| launch(&Target::Page(page.to_path_buf()), store);
    open_link::show(store, address, facts, open, out)
}

/// What a daemon that may not start tells the person to do.
const NEXT_STEPS: &str = "the daemon was not started: it requires a login, and no \
     authenticator is set up. Run `ralphy daemon setup`, then `ralphy daemon install` again";

/// Report the posture, then register the autostart and start the daemon when
/// it may start. A daemon that may not start is not registered either, so the
/// next `install` is the first registration and starts it. `link` then shows
/// the setup link, whatever the start decision was. A link that fails is one
/// line: the daemon is registered and started, so the install did not fail.
fn install_with(
    posture: &install_port::Posture,
    register: impl FnOnce() -> Result<AfterRegistration>,
    start: impl FnOnce() -> Result<()>,
    link: impl FnOnce(&mut dyn Write) -> Result<()>,
    out: &mut impl Write,
) -> Result<()> {
    writeln!(out, "{}", posture.summary)?;
    if !posture.may_start {
        writeln!(out, "{NEXT_STEPS}")?;
        return Ok(());
    }
    let next = register()?;
    writeln!(out, "registered daemon autostart")?;
    match next {
        AfterRegistration::AlreadyRegistered => {}
        AfterRegistration::AlreadyRunning => writeln!(out, "the daemon is already running")?,
        AfterRegistration::NotAsAdministrator => writeln!(
            out,
            "the daemon was not started from this administrator window; \
             it starts when you sign in again"
        )?,
        AfterRegistration::Start => start()?,
    }
    if let Err(e) = link(out) {
        writeln!(out, "could not show the setup link: {e:#}")?;
    }
    Ok(())
}

/// Start the daemon and wait until it answers and has written its pid file.
/// `host add` runs `daemon restart` right after this, and a restart that finds
/// no pid file starts a second daemon. A daemon that never gets there (no name
/// yet, a port in use) is reported, not an error: the registration is in
/// place either way.
fn start_and_wait(store: &Path, port: u16) -> Result<()> {
    start(store)?;
    let up = || {
        super::describe::answers(store, port) && ralphy_daemon::pidfile::read_in(store).is_some()
    };
    if super::restart::started(up, START_TIMEOUT, POLL) {
        outln!("started the daemon");
    } else {
        eoutln!(
            "warning: the daemon did not answer within {}s after the start: see {}",
            START_TIMEOUT.as_secs(),
            store.join("daemon.log").display()
        );
    }
    Ok(())
}

/// The systemd unit is started by systemd, so it stays the daemon's parent and
/// `daemon restart` finds it (`systemctl --user enable --now` in two steps:
/// `enable` ran in the registration).
#[cfg(all(unix, not(target_os = "macos")))]
fn start(_store: &Path) -> Result<()> {
    let status = std::process::Command::new("systemctl")
        .args(["--user", "start", autostart::UNIT_NAME])
        .status()
        .with_context(|| format!("running systemctl --user start {}", autostart::UNIT_NAME))?;
    if !status.success() {
        anyhow::bail!(
            "systemctl --user start {} failed ({status})",
            autostart::UNIT_NAME
        );
    }
    Ok(())
}

/// `launchctl bootstrap` in the registration already started the agent: its
/// plist has `RunAtLoad`.
#[cfg(target_os = "macos")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the start of each system has one signature, and the others can fail"
)]
fn start(_store: &Path) -> Result<()> {
    Ok(())
}

/// The command the `Run` value starts at logon, started now: detached and
/// outside the caller's job object, so it outlives an ssh session.
#[cfg(windows)]
fn start(store: &Path) -> Result<()> {
    let exe = ralphy_proc_util::exe::running_exe()?;
    super::restart::spawn_detached(&exe, &["daemon".to_owned()], store)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_registration_starts_a_daemon() {
        assert_eq!(
            after_registration(false, false, false),
            AfterRegistration::Start
        );
        assert_eq!(
            after_registration(true, false, false),
            AfterRegistration::AlreadyRegistered,
            "a second install only writes the registration again"
        );
        assert_eq!(
            after_registration(true, true, false),
            AfterRegistration::AlreadyRegistered
        );
        assert_eq!(
            after_registration(false, true, false),
            AfterRegistration::AlreadyRunning,
            "a daemon that answers is not started twice"
        );
    }

    /// A fake registration: read it, then write it, as `daemon install` does.
    fn install_on(registered: &std::cell::Cell<bool>) -> AfterRegistration {
        register(
            || Ok(registered.get()),
            || {
                registered.set(true);
                Ok(())
            },
            || false,
            false,
        )
        .expect("a fake registration does not fail")
    }

    #[test]
    fn a_second_install_does_not_start_the_daemon_again() {
        let registered = std::cell::Cell::new(false);
        assert_eq!(install_on(&registered), AfterRegistration::Start);
        assert_eq!(
            install_on(&registered),
            AfterRegistration::AlreadyRegistered
        );
    }

    #[test]
    fn only_windows_refuses_an_elevated_start() {
        assert!(blocks_an_elevated_start(true, true));
        assert!(
            !blocks_an_elevated_start(false, true),
            "root on Linux starts it"
        );
        assert!(!blocks_an_elevated_start(true, false));
    }

    #[test]
    fn an_elevated_windows_shell_registers_but_does_not_start() {
        assert_eq!(
            after_registration(false, false, true),
            AfterRegistration::NotAsAdministrator
        );
    }

    fn posture(may_start: bool) -> install_port::Posture {
        install_port::Posture {
            may_start,
            summary: "port 7258, address 0.0.0.0, login required".to_owned(),
        }
    }

    #[test]
    fn a_shared_install_without_an_authenticator_does_not_start() {
        let started = std::cell::Cell::new(false);
        let mut out = Vec::new();
        install_with(
            &posture(false),
            || Ok(AfterRegistration::Start),
            || {
                started.set(true);
                Ok(())
            },
            |_| Ok(()),
            &mut out,
        )
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(!started.get(), "{out}");
        assert!(out.contains("ralphy daemon setup"), "{out}");
    }

    const SHARED: super::super::shared_host::HostFacts = super::super::shared_host::HostFacts {
        neighbor_answers: false,
        person_accounts: 2,
    };

    /// Run `install_with` for a shared host whose setup is `done` or pending:
    /// whether it registered and started, and what it printed.
    fn shared_install(done: bool) -> (bool, bool, String) {
        let store = tempfile::tempdir().unwrap();
        ralphy_daemon::setup::first_start(store.path(), "host").unwrap();
        if done {
            ralphy_daemon::setup::finish(store.path()).unwrap();
        }
        let posture = install_port::settle_posture(store.path(), &SHARED, 7258).unwrap();
        let (registered, started) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
        let mut out = Vec::new();
        install_with(
            &posture,
            || {
                registered.set(true);
                Ok(AfterRegistration::Start)
            },
            || {
                started.set(true);
                Ok(())
            },
            |_| Ok(()),
            &mut out,
        )
        .unwrap();
        (
            registered.get(),
            started.get(),
            String::from_utf8(out).unwrap(),
        )
    }

    #[test]
    fn install_on_a_shared_host_with_a_pending_setup_starts_the_daemon() {
        let (registered, started, out) = shared_install(false);
        assert!(registered && started, "{out}");
        assert!(!out.contains(NEXT_STEPS), "{out}");
    }

    #[test]
    fn install_on_a_shared_host_with_a_done_setup_keeps_the_refusal() {
        let (registered, started, out) = shared_install(true);
        assert!(!registered && !started, "{out}");
        assert!(out.contains(NEXT_STEPS), "{out}");
    }

    #[test]
    fn daemon_install_opens_the_setup_page_not_the_link() {
        let store = tempfile::tempdir().unwrap();
        let ralphy_daemon::setup::FirstStart::Pending(code) =
            ralphy_daemon::setup::first_start(store.path(), "host").unwrap()
        else {
            panic!("a new store has a pending setup");
        };
        let facts = open_link::Facts {
            terminal: true,
            ssh: false,
            desktop: true,
        };
        let opened = std::cell::RefCell::new(Vec::new());
        let launch = |target: &Target, profile: &Path| {
            opened
                .borrow_mut()
                .push((target.clone(), profile.to_path_buf()));
            Ok(())
        };
        let loopback = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
        let mut out = Vec::new();
        show_link(store.path(), (loopback, 7257), &facts, launch, &mut out).unwrap();
        let printed = String::from_utf8(out).unwrap();
        assert!(
            printed.contains("#setup="),
            "the link is printed: {printed}"
        );
        let page = store.path().join("setup-link.html");
        assert_eq!(
            opened.into_inner(),
            [(Target::Page(page.clone()), store.path().to_path_buf())]
        );
        let url = ralphy_tray::file_url(&page);
        assert!(
            !url.contains(code.expose()) && !url.contains("#setup"),
            "{url}"
        );
    }

    #[test]
    fn an_install_that_may_start_starts_on_the_first_registration() {
        let started = std::cell::Cell::new(false);
        let mut out = Vec::new();
        install_with(
            &posture(true),
            || Ok(AfterRegistration::Start),
            || {
                started.set(true);
                Ok(())
            },
            |_| Ok(()),
            &mut out,
        )
        .unwrap();
        assert!(started.get());
    }
}
