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
