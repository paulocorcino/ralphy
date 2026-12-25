//! The script that writes the keys file, run by the real shell of this computer
//! on a scratch home folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use sha2::{Digest, Sha256};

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

    /// Runs `op` in this home folder, with `input`.
    fn run(&self, op: &HostOp, input: &[u8]) -> Output {
        let mut script = shell_of_the_host(op)
            .current_dir(self.0.path())
            .env("USERPROFILE", self.0.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = script.stdin.take().unwrap();
        stdin.write_all(input).unwrap();
        drop(stdin);
        script.wait_with_output().unwrap()
    }

    /// Writes `NEW` in the place of `OLD`; only `arrives` reaches the script.
    fn write(&self, arrives: &str) -> Output {
        let op = HostOp::WriteKeys {
            admin: false,
            bytes: NEW.len(),
            was: Sha256::digest(OLD).into(),
        };
        self.run(&op, arrives.as_bytes())
    }

    /// Adds `lines` unless the file has the key `unless`; only `arrives` reaches the script.
    fn append(&self, lines: &str, arrives: &str, unless: Option<&str>) -> Output {
        let op = HostOp::AppendKey {
            admin: false,
            bytes: lines.len(),
            unless: unless.map(str::to_owned),
        };
        self.run(&op, arrives.as_bytes())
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

/// Another person changed a letter after Ralphy read the file: the size is the same.
#[test]
fn a_keys_file_that_changed_is_not_written() {
    let home = Home::new();
    let theirs = OLD.replace("OTHER", "ANOTH");
    std::fs::write(home.keys_file(), &theirs).unwrap();
    let out = home.write(NEW);
    assert_eq!(out.status.code(), Some(KEYS_CHANGED), "{out:?}");
    assert_eq!(read(&home.keys_file()), theirs);
    home.assert_no_file_but(&["authorized_keys"]);
}

#[test]
fn a_copy_that_fails_leaves_the_whole_text_beside() {
    let home = Home::new();
    let refusal = refuse_writes(&home.keys_file());
    let out = home.write(NEW);
    drop(refusal);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let list = std::fs::read_dir(home.ssh()).unwrap();
    let mut others: Vec<_> = list.map(|item| item.unwrap().path()).collect();
    others.retain(|path| *path != home.keys_file());
    let [kept] = others.as_slice() else {
        panic!("one file beside the keys file: {others:?}");
    };
    assert_eq!(read(kept), NEW);
    let name = kept.file_name().unwrap().to_str().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains(name), "{name}: {said}");
}

/// The file can be read, and a write into it fails, until the value is dropped.
#[cfg(windows)]
fn refuse_writes(path: &Path) -> std::fs::File {
    let file = std::fs::File::open(path).unwrap();
    file.lock_shared().unwrap();
    file
}

#[cfg(unix)]
fn refuse_writes(path: &Path) -> std::fs::File {
    use std::os::unix::fs::PermissionsExt;
    let file = std::fs::File::open(path).unwrap();
    file.set_permissions(std::fs::Permissions::from_mode(0o400))
        .unwrap();
    file
}

/// The file ends in the middle of a line, and has bytes that are not UTF-8.
#[test]
fn an_append_adds_whole_lines_or_none() {
    let home = Home::new();
    let lines = "restrict ssh-ed25519 NEW1 a\nssh-ed25519 NEW1 a\n";
    let theirs = b"command=\"/home/jos\xe9/x\" ssh-ed25519 OTHER me\r\nssh-ed25519 CUT";
    std::fs::write(home.keys_file(), theirs).unwrap();
    for arrives in ["", lines.split_at(30).0] {
        let out = home.append(lines, arrives, None);
        assert!(!out.status.success(), "{out:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains("did not"), "{said}");
        assert_eq!(std::fs::read(home.keys_file()).unwrap(), theirs);
    }
    let out = home.append(lines, lines, Some("OTHER"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(std::fs::read(home.keys_file()).unwrap(), theirs);

    let out = home.append(lines, lines, Some("NEW1"));
    assert!(out.status.success(), "{out:?}");
    let after = [theirs.as_slice(), b"\n", lines.as_bytes()].concat();
    assert_eq!(std::fs::read(home.keys_file()).unwrap(), after);
    let out = home.append(OLD, OLD, None);
    assert!(out.status.success(), "{out:?}");
    let after = [after.as_slice(), OLD.as_bytes()].concat();
    assert_eq!(std::fs::read(home.keys_file()).unwrap(), after);
    home.assert_no_file_but(&["authorized_keys"]);
}

#[test]
fn an_append_makes_the_keys_file() {
    let home = Home(tempfile::tempdir().unwrap());
    let out = home.append(OLD, OLD, Some("BODY"));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(read(&home.keys_file()), OLD);
}

#[test]
fn an_administrator_on_windows_has_another_keys_file() {
    let written = |admin| {
        let op = HostOp::WriteKeys {
            admin,
            bytes: 7,
            was: [0; 32],
        };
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
