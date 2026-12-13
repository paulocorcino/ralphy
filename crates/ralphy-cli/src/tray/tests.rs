use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;

use super::*;
use crate::daemon::confirm::OpenSession;

#[test]
fn the_tray_starts_the_daemon_from_the_installed_path() {
    let folder = Path::new("programs").join("ralphy");
    for (running, installed) in [
        ("ralphy.exe.old", "ralphy.exe"),
        ("ralphy.exe.old.2", "ralphy.exe"),
        ("ralphy.old", "ralphy"),
        ("ralphy.exe", "ralphy.exe"),
    ] {
        assert_eq!(
            installed_path(&folder.join(running)),
            folder.join(installed),
            "{running}"
        );
    }
}

fn open_session(repo: &str) -> OpenSession {
    OpenSession {
        repo: repo.into(),
        agent: "claude".into(),
        name: None,
    }
}

#[test]
fn the_tray_reads_the_open_consoles_from_their_owner() {
    let two = Sessions::Open(vec![open_session("fincal"), open_session("ralphy")]);
    for (sessions, consoles) in [
        (Sessions::NoDaemon, Consoles::None),
        (Sessions::None, Consoles::None),
        (Sessions::Open(vec![]), Consoles::None),
        (
            Sessions::Open(vec![open_session("fincal")]),
            Consoles::Open(1),
        ),
        (two, Consoles::Open(2)),
        (Sessions::Unknown, Consoles::Unknown),
    ] {
        let shown = format!("{sessions:?}");
        assert_eq!(open_consoles(sessions), consoles, "{shown}");
    }
}

#[test]
fn a_confirmed_quit_stops_a_daemon_with_open_consoles() {
    let daemon = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port for the daemon");
    daemon
        .set_nonblocking(true)
        .expect("a listener that does not wait");
    let port = daemon.local_addr().expect("the daemon's address").port();
    let store = tempfile::tempdir().expect("a temp store");
    let mut hooks = hooks(
        store.path().to_owned(),
        port,
        store.path().join("ralphy.exe"),
    );
    (hooks.stop)().expect("the quit was confirmed, so the stop goes on");
    let asked = daemon.accept();
    assert!(
        matches!(&asked, Err(e) if e.kind() == ErrorKind::WouldBlock),
        "the stop asked the daemon again: {asked:?}"
    );
}

#[test]
fn the_tray_opens_the_address_daemon_status_prints() {
    let address = daemon::ade_address(7257);
    assert_eq!(address, "http://127.0.0.1:7257/");
    assert_eq!(daemon::listener_line(7257), format!("listener: {address}"));
    let store = tempfile::tempdir().expect("a temp store");
    let hooks = hooks(
        store.path().to_owned(),
        7257,
        store.path().join("ralphy.exe"),
    );
    assert_eq!(hooks.url, address);
    assert_eq!(hooks.store, store.path());
}

#[test]
fn the_first_start_opens_the_setup_page_while_the_setup_is_pending() {
    let store = tempfile::tempdir().expect("a temp store");
    let mut hooks = hooks(store.path().to_owned(), 7257, store.path().join("ralphy"));
    let first = setup::first_start(store.path(), "testhost").expect("first start");
    assert!(matches!(first, setup::FirstStart::Pending(_)));
    let page = store.path().join("setup-link.html");
    let target = (hooks.first_target)().expect("the first target");
    assert_eq!(target, Target::Page(page.clone()));
    assert!(page.is_file(), "the page was written");
    setup::finish(store.path()).expect("finish the setup");
    let target = (hooks.first_target)().expect("the first target");
    assert_eq!(target, Target::Address(daemon::ade_address(7257)));
}

fn daemon_entry() -> LoginEntry {
    match autostart::login_system() {
        autostart::LoginSystem::Windows => LoginEntry::DaemonStartup,
        autostart::LoginSystem::Linux => LoginEntry::DaemonUnit,
        autostart::LoginSystem::Macos => LoginEntry::DaemonAgent,
    }
}

#[test]
fn daemon_install_puts_the_tray_at_login_in_a_desktop_session() {
    for no_tray in [false, true] {
        let facts = daemon_login_facts(true, no_tray, Vec::new());
        assert!(facts.desktop_session);
        assert_eq!(facts.no_tray, no_tray);
        let tray_written = daemon_login_plan(&facts)
            .write
            .iter()
            .any(|entry| is_tray_entry(*entry));
        assert_eq!(tray_written, !no_tray, "{no_tray}");
    }
}

#[test]
fn daemon_install_with_no_desktop_session_is_unchanged() {
    let plan = daemon_login_plan(&daemon_login_facts(false, false, Vec::new()));
    assert_eq!(plan.write, vec![daemon_entry()]);
    assert!(plan.remove.is_empty(), "{plan:?}");
}

#[test]
fn no_tray_removes_a_tray_login_entry_left_by_a_desktop_install() {
    let tray = match autostart::login_system() {
        autostart::LoginSystem::Windows => LoginEntry::TrayStartup,
        autostart::LoginSystem::Linux => LoginEntry::TrayAutostart,
        autostart::LoginSystem::Macos => LoginEntry::TrayAgent,
    };
    let plan = daemon_login_plan(&daemon_login_facts(false, true, vec![tray]));
    assert_eq!(plan.write, vec![daemon_entry()]);
    assert_eq!(plan.remove, vec![tray]);
}

fn counting_writers(calls: &std::rc::Rc<std::cell::Cell<u32>>) -> EntryWriters {
    let (menu, login) = (std::rc::Rc::clone(calls), std::rc::Rc::clone(calls));
    EntryWriters {
        menu: Box::new(move || {
            menu.set(menu.get() + 1);
            Ok(())
        }),
        login: Box::new(move || {
            login.set(login.get() + 1);
            Ok(())
        }),
    }
}

#[test]
fn tray_install_with_no_desktop_session_exits_2() {
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let writers = counting_writers(&calls);
    for login in [false, true] {
        let installed = install(false, login, &writers).expect("no error");
        assert_eq!(installed, Installed::NoDesktop);
        assert_eq!(installed.exit_code(), 2);
    }
    assert_eq!(calls.get(), 0, "nothing was written");
    let installed = install(true, true, &writers).expect("writes");
    assert_eq!(installed.exit_code(), 0);
    assert_eq!(calls.get(), 2, "the menu entry and the login entry");
}
