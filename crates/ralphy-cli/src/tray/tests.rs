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

#[test]
fn the_tray_does_not_stop_a_daemon_with_open_consoles() {
    let open = Sessions::Open(vec![OpenSession {
        repo: "fincal".into(),
        agent: "claude".into(),
        name: None,
    }]);
    for refused in [open, Sessions::Unknown] {
        let shown = format!("{refused:?}");
        let error = may_stop(refused).expect_err(&shown);
        assert!(
            format!("{error:#}").contains("ralphy daemon stop"),
            "{shown}"
        );
    }
    for goes_on in [Sessions::NoDaemon, Sessions::None, Sessions::Open(vec![])] {
        let shown = format!("{goes_on:?}");
        assert!(may_stop(goes_on).is_ok(), "{shown}");
    }
}

#[test]
fn the_tray_checks_the_consoles_before_it_stops() {
    let open = Sessions::Open(vec![OpenSession {
        repo: "fincal".into(),
        agent: "claude".into(),
        name: None,
    }]);
    for refused in [open, Sessions::Unknown] {
        let result = stop_without_consoles(
            || refused,
            || panic!("the stop must not run with open consoles"),
        );
        assert!(result.is_err());
    }
    for goes_on in [Sessions::NoDaemon, Sessions::None, Sessions::Open(vec![])] {
        let ran = std::cell::Cell::new(false);
        let result = stop_without_consoles(
            || goes_on,
            || {
                ran.set(true);
                Ok(stop::Stopped::NoDaemon)
            },
        );
        assert!(result.is_ok() && ran.get());
    }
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
