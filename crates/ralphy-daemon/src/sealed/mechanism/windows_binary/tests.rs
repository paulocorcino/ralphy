use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::*;
use crate::sealed::first::{self, Host as SealingHost};
use crate::sealed::mechanism::{
    order_on,
    Mechanism::{self, Fake, Machine, OwnerOnly, Systemd, WindowsAccount},
};
use crate::sealed::ProtectionLevel::{self, System};
use crate::sealed::{
    ensure_store_key_with, first::FirstSealing, open_sealed, seal_owner_only, Secret, StoreKeyError,
};

const KEY: &[u8] = b"32 bytes that stand for the key.";
const NAMED: &str = r"C:\Ralphy bin\ralphy.exe";

/// A Windows computer with a Ralphy, and a distribution on it. The folder is not one for
/// temporary files: such a store never asks the Windows account.
struct Scene {
    root: tempfile::TempDir,
    _host: fake::Installed,
}

impl Scene {
    fn new() -> Scene {
        Scene::with_limit(Duration::from_secs(60))
    }

    fn with_limit(limit: Duration) -> Scene {
        let tests = std::env::current_exe().unwrap();
        let root = tempfile::tempdir_in(tests.parent().unwrap()).unwrap();
        let host = Host {
            is_wsl: true,
            drives: root.path().join("mnt"),
            to_make: limit,
            to_open: limit,
        };
        let scene = Scene {
            root,
            _host: fake::install(host),
        };
        scene.put_binary("Ralphy bin");
        std::fs::create_dir(scene.store()).unwrap();
        scene
    }

    fn store(&self) -> PathBuf {
        self.root.path().join("store")
    }

    fn windows_store(&self) -> PathBuf {
        self.root.path().join("windows")
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.root.path().join("mnt/c").join(name)
    }

    fn put_binary(&self, folder: &str) {
        let name = format!("seal_test_child{}", std::env::consts::EXE_SUFFIX);
        let tests = std::env::current_exe().unwrap();
        let found = tests.ancestors().skip(1).map(|folder| folder.join(&name));
        let built = found.into_iter().find(|path| path.is_file());
        let built = built.expect("the fake binary is built");
        let to = self.folder(folder).join("ralphy.exe");
        std::fs::create_dir_all(self.folder(folder)).unwrap();
        std::fs::hard_link(&built, &to)
            .or_else(|_| std::fs::copy(&built, &to).map(drop))
            .unwrap();
    }

    fn set_mode(&self, mode: &str) {
        std::fs::write(self.folder("Ralphy bin").join("fake-mode"), mode).unwrap();
    }

    /// What a start of the Windows daemon writes.
    fn windows_starts(&self, binary: &str) {
        write_path_file(&self.windows_store(), Path::new(binary)).unwrap();
    }

    fn keep(&self) {
        keep_folder(&self.store(), &self.windows_store()).unwrap();
    }

    /// A store in WSL whose key the Windows account protects, with a token.
    fn sealed() -> Scene {
        let scene = Scene::new();
        scene.windows_starts(NAMED);
        scene.keep();
        let level = ensure_store_key_with(&scene.store(), &[WindowsAccount]).unwrap();
        assert_eq!(level, System);
        seal_owner_only(&scene.store(), &Secret::DaemonToken, b"a token").unwrap();
        scene
    }

    /// The files of the store in a new folder: what a process with no key in memory finds.
    fn in_a_new_process(&self) -> tempfile::TempDir {
        let copy = tempfile::tempdir_in(self.root.path()).unwrap();
        for name in ["store-key", "daemon-token", FOLDER_FILE] {
            std::fs::copy(self.store().join(name), copy.path().join(name)).unwrap();
        }
        copy
    }
}

fn start(store: &Path, mechanisms: &[Mechanism]) -> FirstSealing {
    let host = SealingHost {
        mechanisms,
        delete_old_telegram_config: &|_| Ok(()),
        in_settings: &[],
        add_passphrase: &|_| Ok(()),
    };
    first::run(store, &host, &mut || {})
}

fn token_in(store: &Path) -> Vec<u8> {
    let token = open_sealed(store, &Secret::DaemonToken).unwrap();
    token.expect("a token").to_vec()
}

#[test]
fn no_path_file_keeps_the_machine_binding() {
    let scene = Scene::new();
    let store = scene.store();
    let without = [Systemd, Machine];
    // The daemon was started with the folder, and no Ralphy on Windows wrote its path there.
    std::fs::create_dir_all(scene.windows_store().join("peers")).unwrap();
    scene.keep();
    assert_eq!(order_on("linux", &store), without);
    assert!(!store.join(FOLDER_FILE).exists());

    ensure_store_key_with(&store, &[]).unwrap();
    let key = std::fs::read(store.join("store-key")).unwrap();
    let made = start(&store, &[WindowsAccount, OwnerOnly]);
    assert_eq!(made.level.unwrap(), ProtectionLevel::OwnerOnly);
    assert_eq!(std::fs::read(store.join("store-key")).unwrap(), key);

    // A computer with Linux alone can hold the disk of a Windows with Ralphy.
    scene.windows_starts(NAMED);
    scene.keep();
    assert_ne!(order_on("linux", &store), without);
    let not_wsl = Host {
        is_wsl: false,
        ..Host::this()
    };
    let _host = fake::install(not_wsl);
    assert_eq!(order_on("linux", &store), without);
    std::fs::remove_file(store.join(FOLDER_FILE)).unwrap();
    scene.keep();
    assert!(!store.join(FOLDER_FILE).exists());
}

#[test]
fn a_wsl_store_moves_up_to_the_windows_account() {
    let scene = Scene::new();
    let store = scene.store();
    ensure_store_key_with(&store, &[]).unwrap();
    seal_owner_only(&store, &Secret::DaemonToken, b"a token").unwrap();

    scene.windows_starts(NAMED);
    scene.keep();
    let order = order_on("linux", &store);
    assert_eq!(order, [WindowsAccount, Systemd, Machine]);
    assert_eq!(Machine.stronger(order), Some(&order[..2]));
    // Only a binding to the machine and the owner-only fallback move up.
    assert_eq!(Systemd.stronger(order), None);
    assert_eq!(WindowsAccount.stronger(order), None);

    let moved = start(&store, order);
    assert!(moved.undone.is_empty(), "{:?}", moved.undone);
    assert_eq!(moved.level.unwrap(), System);
    let file = std::fs::read(store.join("store-key")).unwrap();
    assert!(file.starts_with(b"RALPHY-STORE-KEY 1 windows-account\n"));
    assert_eq!(token_in(&store), b"a token");
}

/// The CLI in WSL has no `--peer-store`, and the binary can move between two starts.
#[test]
fn each_process_finds_the_binary_by_itself() {
    let scene = Scene::sealed();
    assert_eq!(token_in(scene.in_a_new_process().path()), b"a token");

    // Windows has Ralphy at another place, and the path file says so.
    scene.put_binary("Other");
    std::fs::remove_dir_all(scene.folder("Ralphy bin")).unwrap();
    scene.windows_starts(r"\\?\c:\Other\ralphy.exe");
    assert_eq!(token_in(scene.in_a_new_process().path()), b"a token");

    // The Windows store moved, and a start of the daemon names the new folder.
    let kept = std::fs::read(scene.store().join(FOLDER_FILE)).unwrap();
    std::fs::remove_dir_all(scene.windows_store()).unwrap();
    scene.keep();
    assert_eq!(
        std::fs::read(scene.store().join(FOLDER_FILE)).unwrap(),
        kept
    );
    let moved = scene.root.path().join("moved");
    write_path_file(&moved, Path::new(r"C:\Other\ralphy.exe")).unwrap();
    keep_folder(&scene.store(), &moved).unwrap();
    assert_eq!(token_in(scene.in_a_new_process().path()), b"a token");
}

#[test]
fn a_missing_windows_binary_is_named() {
    let scene = Scene::sealed();
    let binary = scene.folder("Ralphy bin").join("ralphy.exe");
    let path_file = scene.windows_store().join("peers").join(PATH_FILE);
    let fails = |reason: &str| {
        let copy = scene.in_a_new_process();
        let key = std::fs::read(copy.path().join("store-key")).unwrap();
        // The next mechanism works, and is not asked.
        let made = ensure_store_key_with(copy.path(), &[WindowsAccount, Fake, OwnerOnly]);
        let Err(StoreKeyError::WindowsAccount(said)) = made else {
            panic!("the store key opened or was made again: {made:?}");
        };
        assert!(said.contains(reason), "{said}");
        let secret = open_sealed(copy.path(), &Secret::DaemonToken).unwrap_err();
        let advice = secret.advice();
        assert!(advice.contains(reason), "{advice}");
        let first = "First start the Ralphy daemon on Windows once, or update Ralphy on Windows";
        assert!(advice.contains(first), "{advice}");
        assert!(!advice.to_lowercase().contains("delete"), "{advice}");
        assert_eq!(std::fs::read(copy.path().join("store-key")).unwrap(), key);
    };
    for (mode, reason) in [
        ("old", "error: unrecognized subcommand"),
        ("refuse other-account", "made by another Windows account"),
        ("refuse version", "does not know the version"),
    ] {
        scene.set_mode(mode);
        fails(reason);
    }
    std::fs::remove_file(&binary).unwrap();
    fails("Ralphy on Windows is not at ");
    std::fs::remove_file(path_file).unwrap();
    fails("windows-binary cannot be read");
    std::fs::write(scene.store().join(FOLDER_FILE), "").unwrap();
    fails("this store does not say where Ralphy on Windows is");
}

#[test]
fn a_windows_binary_that_hangs_is_stopped() {
    let scene = Scene::with_limit(Duration::from_millis(300));
    scene.windows_starts(NAMED);
    scene.keep();
    scene.set_mode("hang");
    let started = Instant::now();
    for asked in [protect(&scene.store(), KEY), unprotect(&scene.store(), KEY)] {
        let error = asked.unwrap_err();
        assert!(error.ends_with("did not end in time"), "{error}");
    }
    assert!(started.elapsed() < Duration::from_secs(30));
    // A store with another way is made without the Windows account.
    let level = ensure_store_key_with(&scene.store(), &[WindowsAccount, OwnerOnly]).unwrap();
    assert_eq!(level, ProtectionLevel::OwnerOnly);
    assert!(TO_OPEN > TO_MAKE);
}

#[test]
fn only_a_file_on_a_windows_drive_has_a_path_in_wsl() {
    let path = |named| path_in_wsl(Path::new("/mnt"), named);
    let expected = PathBuf::from("/mnt/c/Users/a b/ralphy.exe");
    assert_eq!(path(r"C:\Users\a b\ralphy.exe"), Some(expected.clone()));
    assert_eq!(path(r"\\?\C:\Users\a b\ralphy.exe"), Some(expected));
    for other in [
        "",
        r"C:\",
        "ralphy.exe",
        r"C:ralphy.exe",
        "/usr/bin/ralphy",
        r"\\server\share\ralphy.exe",
        r"\\?\UNC\server\share\ralphy.exe",
        r"CC:\ralphy.exe",
    ] {
        assert_eq!(path(other), None, "{other}");
    }
}

/// The real binary answers the same on every system, and only Windows does the work.
#[test]
fn the_binary_side_protects_for_wsl_only() {
    let asked = |verb, bytes: &[u8]| {
        let mut said = Vec::new();
        let question = protocol::question(verb, bytes);
        let done = answer_one(question.as_slice(), &mut said).unwrap();
        let read = protocol::read_answer(&said).expect("an answer");
        assert_eq!(done, read.is_ok());
        read
    };
    if cfg!(not(windows)) {
        let refused = protocol::Refusal::System.to_string();
        assert_eq!(asked(Verb::Protect, KEY), Err(refused));
        return;
    }
    let protected = asked(Verb::Protect, KEY).unwrap();
    assert!(!protected.windows(KEY.len()).any(|part| part == KEY));
    assert_eq!(asked(Verb::Open, &protected).unwrap().as_slice(), KEY);
    // The key of a Windows store is another use of the same account.
    let damaged = protocol::Refusal::Damaged.to_string();
    let of_windows = dpapi::protect(KEY).unwrap();
    assert_eq!(asked(Verb::Open, &of_windows), Err(damaged.clone()));
    assert!(asked(Verb::Open, b"not protected").is_err());
    assert_eq!(dpapi::unprotect(&protected), Err(damaged));
}
