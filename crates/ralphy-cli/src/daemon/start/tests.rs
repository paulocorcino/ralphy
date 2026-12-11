use std::cell::RefCell;
use std::path::Path;

use ralphy_daemon::autostart::{launch_agent_path_in, unit_path_in};

use super::*;

const NOT_LOADED: LaunchdAgent = LaunchdAgent::NotLoaded;

/// The commands `start_by` ran and the detached daemons it spawned, with a
/// uid of 501.
struct Recorder {
    commands: RefCell<Vec<Vec<String>>>,
    spawns: RefCell<u32>,
}

impl Recorder {
    fn new() -> Self {
        Self {
            commands: RefCell::new(Vec::new()),
            spawns: RefCell::new(0),
        }
    }

    fn start(&self, route: &StartRoute) {
        let run = |argv: &[String]| {
            self.commands.borrow_mut().push(argv.to_vec());
            Ok(())
        };
        let spawn = || {
            *self.spawns.borrow_mut() += 1;
            Ok(())
        };
        start_by(
            route,
            &Effects {
                run: &run,
                uid: &|| Ok("501".to_owned()),
                spawn: &spawn,
            },
        )
        .expect("the start succeeds");
    }
}

fn write_entry(path: &Path) {
    let folder = path.parent().expect("an entry path has a folder");
    std::fs::create_dir_all(folder).expect("create the entry folder");
    std::fs::write(path, "entry").expect("write the entry");
}

fn argv(words: &[&str]) -> Vec<Vec<String>> {
    vec![words.iter().map(|w| (*w).to_owned()).collect()]
}

#[test]
fn a_daemon_with_a_systemd_unit_starts_through_systemctl() {
    let home = tempfile::tempdir().expect("temp home");
    write_entry(&unit_path_in(home.path()));
    let entries = Entries::under(home.path(), true);

    let route = start_route(System::Linux, &entries, NOT_LOADED);
    assert_eq!(route, StartRoute::Systemd);

    let recorder = Recorder::new();
    recorder.start(&route);
    assert_eq!(
        *recorder.commands.borrow(),
        argv(&["systemctl", "--user", "start", "ralphy-daemon.service"])
    );
}

#[test]
fn a_daemon_with_a_launchd_agent_starts_through_launchctl() {
    let home = tempfile::tempdir().expect("temp home");
    let plist = launch_agent_path_in(home.path());
    write_entry(&plist);
    let entries = Entries::under(home.path(), true);

    let unloaded = start_route(System::MacOs, &entries, NOT_LOADED);
    assert_eq!(unloaded, StartRoute::LaunchdBootstrap(plist.clone()));
    let recorder = Recorder::new();
    recorder.start(&unloaded);
    let plist_arg = plist.display().to_string();
    assert_eq!(
        *recorder.commands.borrow(),
        argv(&["launchctl", "bootstrap", "gui/501", &plist_arg])
    );

    let loaded = start_route(System::MacOs, &entries, LaunchdAgent::Loaded { pid: None });
    assert_eq!(loaded, StartRoute::LaunchdKickstart);
    let recorder = Recorder::new();
    recorder.start(&loaded);
    assert_eq!(
        *recorder.commands.borrow(),
        argv(&["launchctl", "kickstart", "gui/501/dev.ralphy.daemon"])
    );
}

#[test]
fn a_daemon_with_no_manager_starts_detached() {
    let empty = tempfile::tempdir().expect("temp home");
    let none = Entries::under(empty.path(), true);
    for system in [System::Linux, System::MacOs, System::Windows] {
        assert_eq!(
            start_route(system, &none, NOT_LOADED),
            StartRoute::Detached,
            "{system:?} with no entry"
        );
    }

    let full = tempfile::tempdir().expect("temp home");
    write_entry(&unit_path_in(full.path()));
    write_entry(&launch_agent_path_in(full.path()));
    let both = Entries::under(full.path(), true);
    let loaded = LaunchdAgent::Loaded { pid: Some(7) };
    assert_eq!(
        start_route(System::Windows, &both, loaded),
        StartRoute::Detached,
        "Windows has no unit and no agent to start through"
    );
    let scratch = Entries::under(full.path(), false);
    for system in [System::Linux, System::MacOs] {
        assert_eq!(
            start_route(system, &scratch, loaded),
            StartRoute::Detached,
            "{system:?}: the entries run the default store, not this one"
        );
    }

    let recorder = Recorder::new();
    recorder.start(&StartRoute::Detached);
    assert_eq!(*recorder.spawns.borrow(), 1);
    assert!(recorder.commands.borrow().is_empty());
}

#[test]
fn a_managed_start_never_spawns_a_second_daemon() {
    let plist = launch_agent_path_in(Path::new("home"));
    for route in [
        StartRoute::Systemd,
        StartRoute::LaunchdKickstart,
        StartRoute::LaunchdBootstrap(plist),
    ] {
        let spawn = || -> Result<()> { panic!("{route:?} spawned a detached daemon") };
        start_by(
            &route,
            &Effects {
                run: &|_| Ok(()),
                uid: &|| Ok("501".to_owned()),
                spawn: &spawn,
            },
        )
        .expect("the start succeeds");
    }
}
