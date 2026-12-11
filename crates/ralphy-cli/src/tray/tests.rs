use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::time::{Duration, Instant};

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

/// `runlock_test_child`, which cargo builds in a folder above this test binary.
/// A unit test has no `CARGO_BIN_EXE_*`; the suite builds the bin for `tests/`.
fn helper_child() -> PathBuf {
    let name = format!("runlock_test_child{}", std::env::consts::EXE_SUFFIX);
    let test_binary = std::env::current_exe().expect("the test binary");
    test_binary
        .ancestors()
        .map(|folder| folder.join(&name))
        .find(|helper| helper.is_file())
        .expect("cargo builds runlock_test_child with the suite of ralphy-cli")
}

/// Whether `child` exits within ten seconds.
fn exits(child: &mut Child) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if child.try_wait().expect("reading the child").is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_confirmed_quit_stops_a_daemon_with_open_consoles() {
    let daemon = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port for the daemon");
    daemon
        .set_nonblocking(true)
        .expect("a listener that does not wait");
    let port = daemon.local_addr().expect("the daemon's address").port();
    let store = tempfile::tempdir().expect("a temp store");
    let helper = helper_child();
    let mut recorded = Command::new(&helper)
        .spawn()
        .expect("starting the helper child");
    pidfile::write_in(store.path(), recorded.id(), &helper, &[]).expect("writing the pidfile");
    let mut hooks = hooks(
        store.path().to_owned(),
        port,
        store.path().join("ralphy.exe"),
    );
    let stopped = (hooks.stop)();
    let ended = exits(&mut recorded);
    if !ended {
        recorded.kill().expect("ending the helper child");
        recorded.wait().expect("waiting for the helper child");
    }
    stopped.expect("the quit was confirmed, so the stop goes on");
    assert!(ended, "the stop ended the process the pidfile names");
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
