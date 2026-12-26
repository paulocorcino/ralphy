use super::*;

/// A folder with one file only the daemon writes.
pub(super) fn store_at(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).expect("store");
    std::fs::write(dir.join("daemon.toml"), "name = \"x\"").expect("marker");
    dir.to_path_buf()
}

#[test]
fn a_plain_uninstall_keeps_the_store() {
    let home = tempfile::tempdir().expect("scratch");
    let store = store_at(&home.path().join(".ralphy"));
    assert!(!store_goes(&store, StoreChoice::Keep).expect("keep"));
    assert!(store.join("daemon.toml").is_file());
}

/// The answer comes first and the folder goes last: the cleanup of a running
/// ralphy waits for the uninstall to end, so no question may come between.
#[test]
fn the_store_choice_deletes_nothing_until_the_end() {
    let home = tempfile::tempdir().expect("scratch");
    let store = store_at(&home.path().join(".ralphy"));
    assert!(store_goes(&store, StoreChoice::Delete).expect("decide"));
    assert!(
        store.join("daemon.toml").is_file(),
        "the choice deleted the store"
    );
    delete_store(&store).expect("delete");
    assert!(!store.exists());
}

#[cfg(windows)]
#[test]
fn the_cleanup_cmd_keeps_a_hidden_console() {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const BREAKAWAY: u32 = 0x0100_0000;
    let flags = with_hidden_console(CREATE_NO_WINDOW | DETACHED_PROCESS | BREAKAWAY);
    assert_eq!(flags, CREATE_NO_WINDOW | BREAKAWAY);
}

#[test]
fn the_store_is_asked_about_in_a_terminal_and_kept_elsewhere() {
    use StoreChoice::{Ask, Delete, Keep};
    let cases = [
        // (--purge, --yes, terminal)
        ((false, false, true), Ask),
        ((false, true, true), Ask),
        ((false, false, false), Keep),
        ((false, true, false), Keep),
        ((true, false, true), Ask),
        ((true, false, false), Ask),
        ((true, true, false), Delete),
    ];
    for ((purge_it, yes, terminal), want) in cases {
        assert_eq!(
            store_choice(purge_it, yes, terminal),
            want,
            "purge={purge_it} yes={yes} terminal={terminal}"
        );
    }
}

#[test]
fn uninstall_removes_the_launcher_beside_ralphy() {
    let files = installed_files(Path::new("bin"), Path::new("store"));
    for folder in [PathBuf::from("bin"), Path::new("store").join("bin")] {
        assert!(files.contains(&folder.join(binary_name())));
        for name in companions() {
            assert!(
                files.contains(&folder.join(name)),
                "{name} in {}",
                folder.display()
            );
        }
    }
    if cfg!(windows) {
        assert!(files.contains(&PathBuf::from("bin").join("ralphyw.exe")));
    }
}

/// `~/.cargo/bin` is on the user `Path` because rustup put it there:
/// uninstall leaves an entry its install did not add.
#[cfg(windows)]
#[test]
fn uninstall_leaves_a_path_entry_install_did_not_add() {
    let store = tempfile::tempdir().expect("scratch");
    let cargo_bin = Path::new(r"C:\Users\me\.cargo\bin");
    assert!(!path_entry_is_ours(store.path(), cargo_bin));
    path_record::remember(store.path(), cargo_bin).expect("remember");
    assert!(path_entry_is_ours(store.path(), cargo_bin));
}

#[test]
fn the_binary_and_its_parked_copies_go_and_nothing_else() {
    let dir = tempfile::tempdir().expect("scratch");
    let entry = dir.path().join(binary_name());
    for name in [
        format!("{}.old.2", binary_name()),
        format!("{}.older", binary_name()),
        "ralphy-notes".to_owned(),
    ] {
        std::fs::write(dir.path().join(name), "x").expect("seed");
    }
    // `.old` is named by install's own parking, so the two cannot drift.
    std::fs::write(&entry, "x").expect("seed");
    crate::install::park_existing(&entry).expect("park");
    std::fs::write(&entry, "x").expect("seed");

    remove_binary(&entry).expect("remove");

    let mut left: Vec<String> = std::fs::read_dir(dir.path())
        .expect("read")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "ralphy-notes".to_owned(),
            format!("{}.older", binary_name())
        ]
    );
}

#[test]
fn uninstall_removes_the_tray_entries_too() {
    assert_eq!(
        REMOVALS,
        [Removal::DaemonAutostart, Removal::TrayEntries],
        "the tray removal must find no tray login entry, so it restores no daemon entry"
    );
}
