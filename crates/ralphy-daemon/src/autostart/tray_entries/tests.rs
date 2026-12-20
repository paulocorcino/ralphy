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
    let entries = WindowsEntries {
        program: bin.join("ralphy.exe"),
        store: store.clone(),
        daemon_log: store.join("daemon.log"),
        programs_dir: menu,
        startup_dir: home.join("Startup"),
    };
    let login = entries
        .login_shortcut(LoginEntry::TrayStartup)
        .expect("a login entry of Windows");
    assert_eq!(
        login.arguments,
        format!("--log \"{}\" tray --no-window", log.display()),
        "a login start opens no window"
    );
}

#[test]
fn the_autostart_entry_goes_to_the_xdg_config_folder() {
    let root = tempfile::tempdir().expect("tempdir");
    let home = root.path().join("home");
    let config = root.path().join("config");
    assert_eq!(
        autostart_entry_path(&home, Some(&config)),
        config.join("autostart").join("ralphy-tray.desktop")
    );
    assert_eq!(
        autostart_entry_path(&home, None),
        home.join(".config")
            .join("autostart")
            .join("ralphy-tray.desktop")
    );
}

/// Every file and folder under `root`, as paths relative to it, sorted.
fn tree(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("reading a scratch folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            out.push(path.strip_prefix(root).expect("under root").to_path_buf());
        }
    }
    out.sort();
    out
}

#[test]
fn linux_and_macos_uninstall_remove_only_what_install_created() {
    let root = tempfile::tempdir().expect("tempdir");
    let home = root.path();
    let program = home.join("bin").join("ralphy");
    let linux = LinuxEntries {
        program: program.clone(),
        icon: None,
        menu_file: menu_entry_path(home, None),
        autostart_file: autostart_entry_path(home, None),
    };
    let macos = MacosEntries {
        program,
        bundle: super::super::bundle::bundle_path_in(home),
        launch_agents_dir: home.join("Library").join("LaunchAgents"),
    };
    let folders = [
        linux.menu_file.parent().expect("a folder"),
        linux.autostart_file.parent().expect("a folder"),
        macos.bundle.parent().expect("a folder"),
        macos.launch_agents_dir.as_path(),
    ];
    for folder in folders {
        std::fs::create_dir_all(folder).expect("a scratch folder");
        std::fs::write(folder.join("other"), b"x").expect("another file");
    }
    let before = tree(home);
    linux.install_menu().expect("the desktop file");
    linux
        .apply(&LoginPlan {
            write: vec![LoginEntry::DaemonUnit, LoginEntry::TrayAutostart],
            remove: Vec::new(),
        })
        .expect("the autostart entry");
    macos.install_menu().expect("the app bundle");
    macos
        .apply(&LoginPlan {
            write: vec![LoginEntry::DaemonAgent, LoginEntry::TrayAgent],
            remove: Vec::new(),
        })
        .expect("the tray agent");
    let read = |path: &Path| std::fs::read_to_string(path).expect("a desktop file");
    assert!(!read(&linux.menu_file).contains("--no-window"));
    assert!(read(&linux.autostart_file).contains("--no-window"));
    let agent = macos.launch_agents_dir.join("dev.ralphy.tray.plist");
    assert!(agent.is_file());
    let script = macos
        .bundle
        .join("Contents")
        .join("MacOS")
        .join("ralphy-tray");
    assert!(script.is_file() && macos.bundle.join("Contents").join("Info.plist").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&script)
            .expect("the script")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
    }
    linux.uninstall().expect("the linux uninstall");
    macos.uninstall().expect("the macos uninstall");
    assert_eq!(tree(home), before);
}

/// `daemon uninstall` removes the tray's login entry, which starts the daemon,
/// and keeps its menu entry.
#[test]
fn linux_and_macos_daemon_uninstall_removes_the_tray_login_entry() {
    let root = tempfile::tempdir().expect("tempdir");
    let home = root.path();
    let program = home.join("bin").join("ralphy");
    let linux = LinuxEntries {
        program: program.clone(),
        icon: None,
        menu_file: menu_entry_path(home, None),
        autostart_file: autostart_entry_path(home, None),
    };
    let macos = MacosEntries {
        program,
        bundle: super::super::bundle::bundle_path_in(home),
        launch_agents_dir: home.join("Library").join("LaunchAgents"),
    };
    let writes = |write| LoginPlan {
        write,
        remove: Vec::new(),
    };
    linux.install_menu().expect("the desktop file");
    linux
        .apply(&writes(vec![LoginEntry::TrayAutostart]))
        .expect("autostart");
    macos
        .apply(&writes(vec![LoginEntry::TrayAgent]))
        .expect("the agent");
    assert!(macos.bundle.is_dir(), "the agent opens the bundle");
    linux.uninstall_login().expect("the linux login entry");
    macos.uninstall_login().expect("the macos login entry");
    assert!(!linux.autostart_file.exists() && linux.menu_file.is_file());
    let agent = macos.launch_agents_dir.join("dev.ralphy.tray.plist");
    assert!(!agent.exists() && macos.bundle.is_dir());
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
