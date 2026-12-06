//! On Windows the registry is read again before each spawn, so a variable set
//! after the daemon started reaches the next child. The test points the reader
//! at a scratch key under `HKCU\Software\RalphyTest`.
#![cfg(windows)]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use ralphy_daemon::dispatch::{ProcessSpawner, Spawner};
use ralphy_daemon::shell_env::{parse_env, EnvKeys, Hive, RegistryKey};

/// A scratch key, deleted on drop.
struct Scratch {
    root: String,
}

impl Scratch {
    fn new() -> Self {
        let root = format!("Software\\RalphyTest\\{}\\spawn", std::process::id());
        Self { root }
    }

    fn keys(&self) -> EnvKeys {
        let key = |leaf: &str| RegistryKey {
            hive: Hive::CurrentUser,
            path: format!("{}\\{leaf}", self.root),
        };
        EnvKeys {
            system: key("system"),
            user: key("user"),
        }
    }

    fn set_user(&self, name: &str, value: &str) {
        let key = format!("HKCU\\{}\\user", self.root);
        let status = Command::new("reg")
            .args(["add", &key, "/v", name, "/t", "REG_SZ", "/d", value, "/f"])
            .output()
            .expect("run reg add");
        assert!(status.status.success(), "reg add: {status:?}");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let key = format!("HKCU\\{}", self.root);
        let deleted = Command::new("reg").args(["delete", &key, "/f"]).output();
        // A second panic while one unwinds would abort and hide the first.
        if !std::thread::panicking() {
            let out = deleted.expect("run reg delete");
            assert!(out.status.success(), "reg delete: {out:?}");
        }
    }
}

/// The environment a `ralphy` child of a run gets.
fn child_env(cwd: &Path) -> Vec<(String, String)> {
    let program = OsString::from(env!("CARGO_BIN_EXE_shell_env_test_child"));
    let mut child = ProcessSpawner
        .spawn(&program, &[], cwd, None)
        .expect("spawn the child");
    let mut text = String::new();
    std::io::Read::read_to_string(&mut child.take_output().expect("the output"), &mut text)
        .expect("read the child");
    drop(child.wait());
    parse_env(&text).expect("the child's environment")
}

fn value<'a>(vars: &'a [(String, String)], name: &str) -> Option<&'a str> {
    vars.iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn the_registry_is_read_again_before_each_spawn() {
    let scratch = Scratch::new();
    let cwd = tempfile::tempdir().expect("a working directory");
    scratch.set_user("RALPHY_TEST_R", "first");
    ralphy_daemon::shell_env::use_registry_keys(scratch.keys());
    ralphy_daemon::shell_env::start_background();
    assert_eq!(
        value(&child_env(cwd.path()), "RALPHY_TEST_R"),
        Some("first")
    );
    scratch.set_user("RALPHY_TEST_R", "second");
    assert_eq!(
        value(&child_env(cwd.path()), "RALPHY_TEST_R"),
        Some("second")
    );
}
