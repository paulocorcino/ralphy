use super::*;
use std::fs;

/// A file the platform would run: an execute bit on Unix, the suffix of
/// `PATHEXT` on Windows.
fn program(path: &Path) -> PathBuf {
    let path = if cfg!(windows) && path.extension().is_none() {
        path.with_extension("EXE")
    } else {
        path.to_path_buf()
    };
    fs::create_dir_all(path.parent().expect("a folder")).expect("mkdir");
    fs::write(&path, "").expect("write");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    path
}

/// The locator names this file itself, with no search of `PATHEXT`.
const HOST: &str = if cfg!(windows) {
    "agent-host.exe"
} else {
    "agent-host"
};

#[test]
fn the_program_itself_wins_over_every_command() {
    let home = tempfile::tempdir().expect("home");
    let local = tempfile::tempdir().expect("local app data");
    let bin = home.path().join("path");
    let locate = || {
        locate_grok_with(
            Some(&bin.clone().into_os_string()),
            Some(&".EXE;.CMD".into()),
            Some(home.path()),
            Some(local.path()),
        )
    };
    assert_eq!(locate(), None, "nothing is installed");
    // Each install shape is added in the opposite order of the search.
    let shim = program(&local.path().join("cursor-agent").join("cursor-agent.cmd"));
    assert_eq!(locate(), Some(shim), "the folder of the Cursor CLI");
    let agent = program(&bin.join("agent"));
    assert_eq!(locate(), Some(agent), "`agent` on PATH");
    let cursor = program(&bin.join("cursor-agent"));
    assert_eq!(locate(), Some(cursor), "`cursor-agent` before `agent`");
    let grok = program(&bin.join("grok"));
    assert_eq!(locate(), Some(grok), "`grok` before the shared names");
    let host = program(&home.path().join(".grok").join("bin").join(HOST));
    assert_eq!(locate(), Some(host), "the program itself");
}

#[test]
fn the_owned_home_is_in_the_ralphy_folder() {
    let home = std::env::temp_dir().join("op");
    let owned = owned_home_with(None, Some(home.clone())).expect("a home");
    assert_eq!(owned, home.join(".ralphy").join("grok-root"));
    let moved = owned_home_with(Some("store".into()), None).expect("a home");
    assert!(moved.is_absolute(), "{moved:?}");
    assert!(moved.ends_with(Path::new("store").join("grok-root")));
    assert!(owned_home_with(None, None).is_err(), "no home folder");
}
