//! The WSL that a test of this thread runs in: its drives are in a folder of the test.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{keep_folder, write_path_file, Host};
use crate::sealed::mechanism::Mechanism::WindowsAccount;
use crate::sealed::ProtectionLevel::System;
use crate::sealed::{ensure_store_key_with, seal_owner_only, Secret};

pub(super) const NAMED: &str = r"C:\Ralphy bin\ralphy.exe";

thread_local! {
    static CURRENT: RefCell<Option<Host>> = const { RefCell::new(None) };
}

/// Makes this thread run in `host`; the guard puts the real one back.
pub(super) fn install(host: Host) -> Installed {
    CURRENT.with(|current| current.replace(Some(host)));
    Installed
}

pub(super) struct Installed;

impl Drop for Installed {
    fn drop(&mut self) {
        CURRENT.with(|current| current.replace(None));
    }
}

pub(super) fn current() -> Option<Host> {
    CURRENT.with(|current| current.borrow().clone())
}

/// A Windows computer with a Ralphy, and a distribution on it. The folder is not one for
/// temporary files: such a store never asks the Windows account.
pub(crate) struct Scene {
    pub(super) root: tempfile::TempDir,
    _host: Installed,
}

impl Scene {
    pub(crate) fn new() -> Scene {
        Scene::with_limits(Duration::from_secs(60), Duration::from_secs(60))
    }

    pub(crate) fn with_limits(to_make: Duration, to_open: Duration) -> Scene {
        let tests = std::env::current_exe().unwrap();
        let root = tempfile::tempdir_in(tests.parent().unwrap()).unwrap();
        let host = Host {
            is_wsl: true,
            drives: root.path().join("mnt"),
            to_make,
            to_open,
            other_sockets: |host| vec![host.sockets.join("dead"), host.sockets.join("live")],
            sockets: PathBuf::from("sockets"),
        };
        let scene = Scene {
            root,
            _host: install(host),
        };
        scene.put_binary("Ralphy bin");
        std::fs::create_dir(scene.store()).unwrap();
        scene
    }

    pub(crate) fn store(&self) -> PathBuf {
        self.root.path().join("store")
    }

    pub(crate) fn windows_store(&self) -> PathBuf {
        self.root.path().join("windows")
    }

    pub(crate) fn folder(&self, name: &str) -> PathBuf {
        self.root.path().join("mnt/c").join(name)
    }

    pub(crate) fn put_binary(&self, folder: &str) {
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

    pub(crate) fn set_mode(&self, mode: &str) {
        std::fs::write(self.folder("Ralphy bin").join("fake-mode"), mode).unwrap();
    }

    /// How many times the Ralphy on Windows was asked since the last look.
    pub(crate) fn asked(&self) -> usize {
        let file = self.folder("Ralphy bin").join("fake-asked");
        let lines = std::fs::read_to_string(&file).map_or(0, |text| text.lines().count());
        drop(std::fs::remove_file(file));
        lines
    }

    /// What a start of the Windows daemon writes.
    pub(crate) fn windows_starts(&self, binary: &str) {
        write_path_file(&self.windows_store(), Path::new(binary)).unwrap();
    }

    pub(crate) fn keep(&self) {
        keep_folder(&self.store(), &self.windows_store()).unwrap();
    }

    /// A store in WSL whose key the Windows account protects, with a token.
    pub(crate) fn sealed() -> Scene {
        let scene = Scene::new();
        scene.windows_starts(NAMED);
        scene.keep();
        let level = ensure_store_key_with(&scene.store(), &[WindowsAccount]).unwrap();
        assert_eq!(level, System);
        seal_owner_only(&scene.store(), &Secret::DaemonToken, b"a token").unwrap();
        scene
    }

    /// The files of the store in a new folder: what a process with no key in memory finds.
    pub(crate) fn in_a_new_process(&self) -> tempfile::TempDir {
        self.copy_of(&self.store())
    }

    pub(crate) fn copy_of(&self, store: &Path) -> tempfile::TempDir {
        let copy = tempfile::tempdir_in(self.root.path()).unwrap();
        for item in std::fs::read_dir(store).unwrap() {
            let from = item.unwrap().path();
            if from.is_file() {
                std::fs::copy(&from, copy.path().join(from.file_name().unwrap())).unwrap();
            }
        }
        copy
    }
}
