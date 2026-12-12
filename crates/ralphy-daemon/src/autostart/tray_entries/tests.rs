//! The tray's entries, every folder a temp folder: never the real Start menu or
//! Startup folder of the person running the tests.

use super::*;

/// The tray's shortcut opens the windowless launcher beside `ralphy.exe`, with
/// the tray log of the store and `tray`.
#[test]
fn the_menu_shortcut_opens_the_tray_with_no_console() {
    let home = Path::new("home").join("me");
    let bin = home.join(".local").join("bin");
    let store = home.join(".ralphy");
    let menu = home.join("Programs");
    let shortcut = tray_shortcut(&bin.join("ralphy.exe"), &store, &menu);
    assert_eq!(shortcut.link, menu.join("Ralphy.lnk"));
    assert_eq!(shortcut.target, bin.join("ralphyw.exe"));
    let log = store.join("tray.log");
    assert_eq!(
        shortcut.arguments,
        format!("--log \"{}\" tray", log.display())
    );
    assert_eq!(shortcut.working_dir, bin);
}

#[cfg(windows)]
mod on_windows {
    use super::*;

    /// Temp folders for the entries, with a launcher file for the shortcuts to open.
    struct Scratch {
        _root: tempfile::TempDir,
        entries: WindowsEntries,
    }

    fn scratch() -> Scratch {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = |name: &str| {
            let path = root.path().join(name);
            std::fs::create_dir_all(&path).expect("a scratch folder");
            path
        };
        let bin = dir("bin");
        std::fs::write(bin.join("ralphyw.exe"), b"").expect("a launcher file");
        let entries = WindowsEntries {
            program: bin.join("ralphy.exe"),
            store: dir("store"),
            daemon_log: root.path().join("store").join("daemon.log"),
            programs_dir: dir("Programs"),
            startup_dir: dir("Startup"),
        };
        Scratch {
            _root: root,
            entries,
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("reading a scratch folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn applying_the_windows_plan_leaves_one_login_entry() {
        let s = scratch();
        let startup = &s.entries.startup_dir;
        std::fs::write(startup.join("Ralphy daemon.lnk"), b"old").expect("the daemon entry");
        let plan = LoginPlan {
            write: vec![LoginEntry::TrayStartup],
            remove: vec![LoginEntry::DaemonStartup],
        };
        apply(&plan, &s.entries).expect("applying the plan");
        assert_eq!(names(startup), vec!["Ralphy.lnk".to_owned()]);
    }

    #[test]
    fn tray_uninstall_removes_only_what_install_created() {
        let s = scratch();
        let (menu, startup) = (&s.entries.programs_dir, &s.entries.startup_dir);
        install_menu(&s.entries).expect("the menu shortcut");
        let plan = LoginPlan {
            write: vec![LoginEntry::TrayStartup],
            remove: Vec::new(),
        };
        apply(&plan, &s.entries).expect("the login shortcut");
        std::fs::write(menu.join("Other.lnk"), b"x").expect("another menu file");
        std::fs::write(startup.join("Ralphy daemon.lnk"), b"x").expect("another login file");
        assert!(menu.join("Ralphy.lnk").is_file() && startup.join("Ralphy.lnk").is_file());
        uninstall(&s.entries).expect("uninstalling");
        assert_eq!(names(menu), vec!["Other.lnk".to_owned()]);
        assert_eq!(names(startup), vec!["Ralphy daemon.lnk".to_owned()]);
    }
}
