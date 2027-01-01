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
        LoginSystem::Windows => LoginEntry::DaemonStartup,
        LoginSystem::Linux => LoginEntry::DaemonUnit,
        LoginSystem::Macos => LoginEntry::DaemonAgent,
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

/// On a Mac it adds the tray over SSH too, unless the person turned it off.
#[test]
fn daemon_install_with_no_desktop_session_adds_the_tray_on_a_mac_only() {
    let mac = cfg!(target_os = "macos");
    for (recorded, tray) in [(None, mac), (Some(LoginChoice::Off), false)] {
        let mut plan = daemon_login_plan(&daemon_login_facts(false, false, Vec::new()));
        keep_turned_off(&mut plan, false, recorded);
        let wrote_tray = plan.write.iter().any(|entry| is_tray_entry(*entry));
        assert!(plan.write.contains(&daemon_entry()), "{recorded:?}");
        assert_eq!(wrote_tray, tray, "{recorded:?}");
        assert!(plan.remove.is_empty(), "{plan:?}");
    }
}

#[test]
fn only_an_install_over_ssh_follows_a_tray_that_was_turned_off() {
    let all = LoginPlan {
        write: vec![LoginEntry::DaemonAgent, LoginEntry::TrayAgent],
        remove: Vec::new(),
    };
    let off = Some(LoginChoice::Off);
    for (desktop, recorded, kept) in [(false, off, 1), (true, off, 2), (false, None, 2)] {
        let mut plan = all.clone();
        keep_turned_off(&mut plan, desktop, recorded);
        assert_eq!(plan.write, all.write[..kept], "{desktop} {recorded:?}");
    }
}

#[test]
fn an_update_adds_the_tray_to_a_mac_that_did_not_refuse_it() {
    use LoginSystem::{Linux, Macos, Windows};
    for (system, at_login, recorded, adds) in [
        (Macos, true, None, true),
        (Macos, true, Some(LoginChoice::Tray), true),
        (Macos, true, Some(LoginChoice::Off), false),
        (Macos, true, Some(LoginChoice::DaemonOnly), false),
        (Macos, false, None, false),
        (Linux, true, None, false),
        (Windows, true, None, false),
    ] {
        let got = belongs_after_update(system, at_login, recorded);
        assert_eq!(got, adds, "{system:?} {at_login} {recorded:?}");
    }
}

#[test]
fn no_tray_removes_a_tray_login_entry_left_by_a_desktop_install() {
    let tray = match autostart::login_system() {
        LoginSystem::Windows => LoginEntry::TrayStartup,
        LoginSystem::Linux => LoginEntry::TrayAutostart,
        LoginSystem::Macos => LoginEntry::TrayAgent,
    };
    let plan = daemon_login_plan(&daemon_login_facts(false, true, vec![tray]));
    assert_eq!(plan.write, vec![daemon_entry()]);
    assert_eq!(plan.remove, vec![tray]);
}

type Calls = std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>;

fn recording_writers(calls: &Calls) -> EntryWriters {
    let writer = |name: &'static str| -> Box<dyn Fn() -> Result<()>> {
        let calls = std::rc::Rc::clone(calls);
        Box::new(move || {
            calls.borrow_mut().push(name);
            Ok(())
        })
    };
    EntryWriters {
        menu: writer("menu"),
        login: writer("login"),
        no_login: writer("no login"),
    }
}

#[test]
fn tray_install_with_no_desktop_session_exits_2() {
    let calls = Calls::default();
    let writers = recording_writers(&calls);
    let store = tempfile::tempdir().expect("a temp store");
    for asked in [None, Some(false), Some(true)] {
        let installed = install(false, asked, store.path(), &writers).expect("no error");
        assert_eq!(installed, Installed::NoDesktop);
        assert_eq!(installed.exit_code(), 2);
    }
    assert!(calls.borrow().is_empty(), "nothing was written");
    let recorded = login_choice::load(store.path()).expect("the choice");
    assert_eq!(recorded, None, "nothing was recorded");
    let installed = install(true, None, store.path(), &writers).expect("writes");
    assert_eq!(installed.exit_code(), 0);
}

/// Each install runs on the store the one before it left.
#[test]
fn an_install_with_no_flag_follows_what_the_user_chose() {
    let calls = Calls::default();
    let writers = recording_writers(&calls);
    let store = tempfile::tempdir().expect("a temp store");
    for (asked, wanted) in [
        (None, vec!["menu", "login"]),
        (Some(false), vec!["menu", "no login"]),
        (None, vec!["menu"]),
        (Some(true), vec!["menu", "login"]),
        (None, vec!["menu", "login"]),
    ] {
        calls.borrow_mut().clear();
        install(true, asked, store.path(), &writers).expect("the install");
        assert_eq!(*calls.borrow(), wanted, "{asked:?}");
    }
    login_choice::save(store.path(), LoginChoice::DaemonOnly).expect("record");
    calls.borrow_mut().clear();
    install(true, None, store.path(), &writers).expect("the install");
    assert_eq!(*calls.borrow(), ["menu"], "--no-tray is followed");
    install(true, Some(false), store.path(), &writers).expect("the install");
    let recorded = login_choice::load(store.path()).expect("the choice");
    assert_eq!(
        recorded,
        Some(LoginChoice::DaemonOnly),
        "--no-login keeps it"
    );
}

/// What the menu turned off, the next install leaves off.
#[test]
fn the_menu_item_changes_the_login_entry_and_records_it() {
    let calls = Calls::default();
    let writers = recording_writers(&calls);
    let store = tempfile::tempdir().expect("a temp store");
    for (on, wrote, choice) in [
        (false, "no login", LoginChoice::Off),
        (true, "login", LoginChoice::Tray),
    ] {
        calls.borrow_mut().clear();
        set_login(on, store.path(), &writers).expect("the change");
        assert_eq!(*calls.borrow(), [wrote]);
        let recorded = login_choice::load(store.path()).expect("the choice");
        assert_eq!(recorded, Some(choice));
    }
}

#[test]
fn daemon_install_records_the_tray_it_wrote_or_refused() {
    for (desktop, no_tray, choice) in [
        (true, false, Some(LoginChoice::Tray)),
        (true, true, Some(LoginChoice::DaemonOnly)),
        (
            false,
            false,
            cfg!(target_os = "macos").then_some(LoginChoice::Tray),
        ),
    ] {
        let plan = daemon_login_plan(&daemon_login_facts(desktop, no_tray, Vec::new()));
        assert_eq!(
            daemon_login_choice(no_tray, &plan),
            choice,
            "{desktop} {no_tray}"
        );
    }
}

#[test]
fn an_unknown_login_choice_is_an_error() {
    let store = tempfile::tempdir().expect("a temp store");
    std::fs::write(store.path().join("tray-login"), "maybe").expect("a bad file");
    let error = login_choice::load(store.path()).expect_err("an unknown word");
    assert!(error.to_string().contains("maybe"), "{error}");
}
