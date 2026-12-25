use super::super::tests::store_at;
use super::*;

fn purge(store: &Path, yes: bool) -> Result<()> {
    if purge_wanted(store, yes)? {
        delete_store(store)?;
    }
    Ok(())
}

#[test]
fn purge_deletes_the_store_and_nothing_beside_it() {
    let home = tempfile::tempdir().expect("scratch");
    let store = home.path().join(".ralphy");
    std::fs::create_dir_all(store.join("peers")).expect("store");
    std::fs::write(store.join("daemon.log"), "log").expect("log");
    std::fs::write(store.join("peers").join("a.toml"), "peer").expect("peer");
    std::fs::write(home.path().join("notes.txt"), "keep").expect("sibling");

    purge(&store, true).expect("purge");

    assert!(!store.exists());
    assert!(
        home.path().join("notes.txt").is_file(),
        "a file beside the store stays"
    );
}

#[test]
fn purge_refuses_every_folder_that_is_not_ralphys_own() {
    let root = tempfile::tempdir().expect("scratch");
    let root = std::fs::canonicalize(root.path()).expect("canonical");
    let home = root.join("home");
    let default_store = store_at(&home.join(".ralphy"));
    let project = store_at(&root.join("code").join("app"));
    std::fs::create_dir_all(project.join(".git")).expect("repo");
    let runs = store_at(&project.join(".ralphy"));
    let plain = root.join("photos");
    std::fs::create_dir_all(&plain).expect("plain");
    std::fs::write(plain.join("a.jpg"), "x").expect("photo");

    let refusal = |store: &Path| purge_refusal(store, Some(&home), Some(&default_store));
    assert_eq!(
        refusal(&home),
        Some("it is the home folder or a folder above it")
    );
    assert_eq!(
        refusal(&root),
        Some("it is the home folder or a folder above it")
    );
    assert_eq!(refusal(&project), Some("it is a project"));
    assert_eq!(
        refusal(&runs),
        Some("it is the `.ralphy` folder of a project")
    );
    assert_eq!(
        refusal(&plain),
        Some("it holds none of the files the daemon writes")
    );
    assert_eq!(refusal(Path::new("store")), Some("it is a relative path"));
    assert_eq!(refusal(&default_store), None);

    // A home folder kept in git (dotfiles) still lets its own store go.
    std::fs::create_dir_all(home.join(".git")).expect("dotfiles");
    assert_eq!(refusal(&default_store), None);

    let err = purge(&runs, true).expect_err("a project's .ralphy is refused");
    assert!(err.to_string().contains("of a project"), "{err}");
    assert!(runs.join("daemon.toml").is_file(), "nothing was deleted");
}

/// Windows compares paths without case, so a home spelled in other letters
/// is still the home folder.
#[cfg(windows)]
#[test]
fn purge_compares_windows_paths_without_case() {
    let home = Path::new(r"C:\Users\Me");
    assert_eq!(
        purge_refusal(Path::new(r"c:\users"), Some(home), None),
        Some("it is the home folder or a folder above it")
    );
}

#[test]
fn a_size_reads_in_kilobytes_or_megabytes() {
    assert_eq!(readable_size(0), "0 KB");
    assert_eq!(readable_size(1500), "2 KB");
    assert_eq!(readable_size(5 * 1024 * 1024 + 1024 * 512), "5.5 MB");
}

/// A link in the store to a file outside it: the purge removes the link, never
/// what it points at.
#[cfg(unix)]
#[test]
fn purge_does_not_follow_a_link_out_of_the_store() {
    let home = tempfile::tempdir().expect("scratch");
    let outside = home.path().join("keep.txt");
    std::fs::write(&outside, "keep").expect("outside");
    let store = store_at(&home.path().join(".ralphy"));
    std::os::unix::fs::symlink(&outside, store.join("link")).expect("link");
    std::os::unix::fs::symlink(home.path(), store.join("home-link")).expect("dir link");

    purge(&store, true).expect("purge");

    assert!(!store.exists());
    assert_eq!(
        std::fs::read_to_string(&outside).expect("still there"),
        "keep"
    );
}

#[test]
fn purge_removes_the_key_and_the_sealed_files() {
    use ralphy_daemon::sealed::{ensure_store_key, seal_owner_only, Secret};

    let home = tempfile::tempdir().expect("scratch");
    let store = home.path().join(".ralphy");
    std::fs::create_dir_all(&store).expect("store");
    ensure_store_key(&store).expect("a store key");
    seal_owner_only(&store, &Secret::DaemonToken, b"a secret value").expect("a sealed secret");
    let sealed = Secret::DaemonToken.path_in(&store);
    let key = store.join("store-key");
    assert!(
        key.is_file() && sealed.is_file(),
        "the store has both before the purge"
    );

    purge(&store, true).expect("purge");

    assert!(!key.exists(), "the store key goes");
    assert!(!sealed.exists(), "the sealed file goes");
    assert!(!store.exists());
}

/// The files of the store name what the system keeps of the store key.
#[test]
fn purge_forgets_the_store_key_before_the_store() {
    for refused in [false, true] {
        let home = tempfile::tempdir().expect("scratch");
        let store = store_at(&home.path().join(".ralphy"));
        std::fs::write(store.join("store-key"), "a key").expect("store key");
        let mut asked = 0;
        let deleted = delete_store_after(&store, |of| {
            asked += 1;
            assert_eq!(of, store);
            assert!(
                of.join("store-key").is_file() && of.join("daemon.toml").is_file(),
                "the store went first"
            );
            anyhow::ensure!(!refused, "the login keychain is locked");
            Ok(())
        });
        deleted.expect("the purge goes on");
        assert_eq!(asked, 1);
        assert!(!store.exists());
    }
}
