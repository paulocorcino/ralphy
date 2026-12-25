//! The script that writes the keys file, run by the real shell of this computer
//! on a scratch home folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use super::*;

const OLD: &str = "ssh-ed25519 OTHER me@laptop\nssh-ed25519 BODY ralphy-peer@anvil\n";
const NEW: &str = "ssh-ed25519 OTHER me@laptop\r\nssh-ed25519 LAST caf\u{e9}, no end of line";

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        let home = Home(tempfile::tempdir().unwrap());
        std::fs::create_dir(home.ssh()).unwrap();
        std::fs::write(home.keys_file(), OLD).unwrap();
        home
    }

    fn ssh(&self) -> PathBuf {
        self.0.path().join(".ssh")
    }

    fn keys_file(&self) -> PathBuf {
        self.ssh().join("authorized_keys")
    }

    /// Writes `NEW`, of which only `arrives` reaches the script.
    fn write(&self, arrives: &str) -> Output {
        let op = HostOp::WriteKeys {
            admin: false,
            bytes: NEW.len(),
        };
        let mut script = shell_of_the_host(&op)
            .current_dir(self.0.path())
            .env("USERPROFILE", self.0.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = script.stdin.take().unwrap();
        input.write_all(arrives.as_bytes()).unwrap();
        drop(input);
        script.wait_with_output().unwrap()
    }

    fn assert_no_file_but(&self, names: &[&str]) {
        let list = std::fs::read_dir(self.ssh()).unwrap();
        let mut found: Vec<_> = list
            .map(|item| item.unwrap().file_name().into_string().unwrap())
            .collect();
        found.sort();
        assert_eq!(found, names);
    }
}

/// `op` as `sshd` starts it on this computer.
#[cfg(windows)]
fn shell_of_the_host(op: &HostOp) -> Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("cmd");
    cmd.arg("/c")
        .raw_arg(render(Some(HostOs::Windows), op).unwrap());
    cmd
}

#[cfg(unix)]
fn shell_of_the_host(op: &HostOp) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(render(Some(HostOs::Linux), op).unwrap());
    cmd
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_cut_write_keeps_the_keys_file() {
    let home = Home::new();
    for arrives in ["", NEW.split_at(40).0] {
        let out = home.write(arrives);
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{out:?}");
        assert!(said.contains("did not arrive"), "{said}");
        assert_eq!(read(&home.keys_file()), OLD);
        home.assert_no_file_but(&["authorized_keys"]);
    }
}

/// The same file has the new text, so it keeps its owner and its rights.
#[test]
fn a_whole_write_goes_into_the_same_keys_file() {
    let home = Home::new();
    let same = home.ssh().join("same");
    std::fs::hard_link(home.keys_file(), &same).unwrap();
    let out = home.write(NEW);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(&home.keys_file()), NEW);
    assert_eq!(read(&same), NEW);
    home.assert_no_file_but(&["authorized_keys", "same"]);
}

#[test]
fn an_administrator_on_windows_has_another_keys_file() {
    let written = |admin| {
        let op = HostOp::WriteKeys { admin, bytes: 7 };
        render(Some(HostOs::Windows), &op).unwrap()
    };
    let shared = r"'C:\ProgramData\ssh\administrators_authorized_keys'";
    assert!(written(true).contains(shared), "{}", written(true));
    assert!(!written(false).contains(shared), "{}", written(false));
    // cmd.exe cannot pass either inside the quoted script.
    let script = written(true);
    let script = script
        .split_once('"')
        .and_then(|(_, rest)| rest.strip_suffix('"'))
        .expect("the script is quoted");
    assert!(!script.contains('"') && !script.contains('%'), "{script}");
}
