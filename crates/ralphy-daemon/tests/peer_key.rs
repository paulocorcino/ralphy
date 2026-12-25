//! The generations of the peer key (ADR-0110 D2), made by `ssh_test_child` in
//! place of `ralphy` and of `ssh-keygen`, and twice by the real `ssh-keygen`.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use ralphy_daemon::peer::key::{current_key, current_key_path, key_path_in, ssh_keygen, PeerKey};
use ralphy_daemon::peer::tunnel::ssh_program;

const CHILD: &str = env!("CARGO_BIN_EXE_ssh_test_child");

struct Scene {
    root: tempfile::TempDir,
}

impl Scene {
    /// A sealed store, and a folder with a fake `ssh-keygen` beside `ssh`.
    fn new() -> Scene {
        let root = tempfile::tempdir().expect("a temp folder");
        let scene = Scene { root };
        std::fs::create_dir(scene.bin()).expect("a folder");
        ralphy_daemon::sealed::ensure_store_key(&scene.store()).expect("a store key");
        std::fs::copy(CHILD, scene.program("ssh-keygen")).expect("copy the fake");
        scene
    }

    fn store(&self) -> PathBuf {
        self.root.path().join("store")
    }

    fn bin(&self) -> PathBuf {
        self.root.path().join("bin")
    }

    fn program(&self, name: &str) -> PathBuf {
        let extension = std::env::consts::EXE_EXTENSION;
        self.bin().join(name).with_extension(extension)
    }

    /// Changes what the fake `ssh-keygen` does.
    fn mode(&self, mode: &str) {
        std::fs::write(self.bin().join("mode"), mode).expect("the mode file");
    }

    /// Gets the peer key as `ralphy host add` does, with the fake `ssh-keygen`.
    fn ensure(&self) -> Output {
        ensure(&self.store(), &self.program("ssh"))
    }

    fn argv_log(&self) -> String {
        std::fs::read_to_string(self.bin().join("argv.log")).unwrap_or_default()
    }

    fn pointer(&self) -> Option<String> {
        std::fs::read_to_string(self.store().join("ssh").join("peer-key.json")).ok()
    }

    /// The names in the folder of the peer key, with no lock file.
    fn files(&self) -> Vec<String> {
        let listing = std::fs::read_dir(self.store().join("ssh")).expect("the key folder");
        let mut names: Vec<_> = listing
            .map(|item| {
                item.expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("a name")
            })
            .filter(|name| name != "peer-key.lock")
            .collect();
        names.sort();
        names
    }

    fn passphrase_file(&self) -> PathBuf {
        let mut path = current_key_path(&self.store())
            .expect("the pointer")
            .expect("a key")
            .into_os_string();
        path.push(".passphrase");
        path.into()
    }
}

fn ensure(store: &Path, ssh: &Path) -> Output {
    Command::new(CHILD)
        .arg(store)
        .arg(ssh)
        .stdin(Stdio::null())
        .output()
        .expect("run the helper")
}

/// The next start of the daemon, with the `ssh-keygen` beside `ssh`.
fn first_sealing(store: &Path, ssh: &Path) -> Output {
    Command::new(CHILD)
        .arg(store)
        .env("RALPHY_DAEMON_SSH_OVERRIDE", ssh)
        .stdin(Stdio::null())
        .output()
        .expect("run the helper")
}

fn assert_ok(out: &Output) {
    assert!(out.status.success(), "{}", said(out));
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn ssh_keygen_gets_no_passphrase_argument() {
    let scene = Scene::new();
    assert_ok(&scene.ensure());
    let key = current_key(&scene.store()).unwrap().expect("a key");
    let path = key.path.display();
    assert_eq!(
        scene.argv_log(),
        format!("-q -t ed25519 -C ralphy-peer@test -f {path}\n-y -f {path}\n")
    );
    let passphrase = key.passphrase.expect("a passphrase");
    let sealed = std::fs::read(scene.passphrase_file()).unwrap();
    let plain = passphrase.expose().as_bytes();
    assert!(!sealed.windows(plain.len()).any(|part| part == plain));
}

#[test]
fn a_failed_keygen_leaves_the_pointer() {
    let scene = Scene::new();
    let none: [String; 0] = [];
    for (mode, why) in [
        ("fail", "the disk is full"),
        ("silent", "has no passphrase"),
        ("mixed", "do not match"),
        ("closed", "did not open with its passphrase"),
        ("other", "shows another public half"),
    ] {
        scene.mode(mode);
        let out = scene.ensure();
        assert!(!out.status.success() && said(&out).contains(why), "{out:?}");
        assert_eq!((scene.pointer(), scene.files()), (None, none.to_vec()));
    }

    // The pointer names a key that nothing opens again, so a new one is made.
    scene.mode("");
    assert_ok(&scene.ensure());
    std::fs::remove_file(scene.passphrase_file()).unwrap();
    let before = (scene.pointer(), scene.files());
    scene.mode("fail");
    assert!(!scene.ensure().status.success());
    assert_eq!((scene.pointer(), scene.files()), before);
    scene.mode("");
    assert_ok(&scene.ensure());
    assert_ne!(scene.pointer(), before.0);
}

#[test]
fn a_passphrase_is_never_replaced() {
    let scene = Scene::new();
    assert_ok(&scene.ensure());
    let file = scene.passphrase_file();
    let sealed = std::fs::read(&file).unwrap();
    let (pointer, runs) = (scene.pointer(), scene.argv_log());
    assert_ok(&scene.ensure());
    assert_eq!(std::fs::read(&file).unwrap(), sealed);

    // One that does not open is an error, never a reason to make another.
    std::fs::write(&file, b"RALPHY-SEALED 1\n").unwrap();
    let out = scene.ensure();
    let why = said(&out);
    assert!(!out.status.success());
    assert!(
        why.contains("passphrase of the peer key does not open"),
        "{why}"
    );
    let name = file.file_name().unwrap().to_str().unwrap();
    assert!(why.contains(&format!("ssh/{name}")), "{why}");
    assert!(why.contains("ralphy host add"), "{why}");
    assert_eq!(std::fs::read(&file).unwrap(), b"RALPHY-SEALED 1\n");
    assert_eq!((scene.pointer(), scene.argv_log()), (pointer, runs));
}

/// The key of an older version, made by the real `ssh-keygen` with no passphrase.
fn make_old_key(store: &Path, keygen: &Path) -> PathBuf {
    let path = key_path_in(store);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the key folder");
    let made = Command::new(keygen)
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "an old key", "-f"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .expect("run ssh-keygen");
    assert_ok(&made);
    path
}

#[test]
fn the_first_sealing_runs_ssh_keygen_on_a_copy() {
    let scene = Scene::new();
    let ssh = ssh_program().expect("OpenSSH on this computer");
    let keygen = ssh_keygen(&ssh).expect("ssh-keygen on this computer");
    let old = make_old_key(&scene.store(), &keygen);
    let plain = std::fs::read(&old).unwrap();

    // The key says that it has no passphrase, and `ssh-keygen` asks for one.
    scene.mode("old");
    let out = first_sealing(&scene.store(), &scene.program("ssh"));
    assert!(!out.status.success());
    let why = said(&out);
    assert!(why.contains("already has a passphrase"), "{why}");
    assert_eq!(scene.files(), ["peer_ed25519", "peer_ed25519.pub"]);
    assert_eq!(std::fs::read(&old).unwrap(), plain);

    let log = scene.argv_log();
    let args = log.trim().strip_prefix("-q -p -f ").expect(&log);
    let copy = Path::new(args);
    assert_eq!(copy.parent(), old.parent());
    assert_ne!(copy, old);

    // The encrypted copy does not open, so the old key is still the only one.
    scene.mode("closed");
    let why = said(&first_sealing(&scene.store(), &scene.program("ssh")));
    assert!(why.contains("did not open with its passphrase"), "{why}");
    assert_eq!(scene.files(), ["peer_ed25519", "peer_ed25519.pub"]);
    assert_eq!(std::fs::read(&old).unwrap(), plain);
}

/// The daemon answers nobody while its start waits, and `ralphy daemon restart`
/// waits 10 s. Each run takes 3 s here, so the two runs share one limit.
#[test]
fn a_slow_ssh_keygen_does_not_hold_the_start() {
    let scene = Scene::new();
    let ssh = ssh_program().expect("OpenSSH on this computer");
    let keygen = ssh_keygen(&ssh).expect("ssh-keygen on this computer");
    make_old_key(&scene.store(), &keygen);
    scene.mode("slow");
    let begun = Instant::now();
    let out = first_sealing(&scene.store(), &scene.program("ssh"));
    assert!(begun.elapsed() < Duration::from_secs(8));
    assert!(said(&out).contains("did not end in"), "{out:?}");
    assert_eq!(scene.files(), ["peer_ed25519", "peer_ed25519.pub"]);
}

/// With the `ssh-keygen` of this computer, as [`a_generated_key_needs_its_passphrase`].
#[test]
fn encrypting_keeps_the_public_half() {
    let scene = Scene::new();
    let ssh = ssh_program().expect("OpenSSH on this computer");
    let keygen = ssh_keygen(&ssh).expect("ssh-keygen on this computer");
    let old = make_old_key(&scene.store(), &keygen);
    let public = std::fs::read_to_string(old.with_extension("pub")).unwrap();

    assert_ok(&first_sealing(&scene.store(), &ssh));
    let key = current_key(&scene.store()).unwrap().expect("a key");
    assert_eq!(key.public_line, public.trim());
    assert!(!old.exists());
    assert_opens_only_with_its_passphrase(&keygen, &key);
}

/// With the `ssh-keygen` of this computer: the prompts and the file format are
/// the ones of OpenSSH.
#[test]
fn a_generated_key_needs_its_passphrase() {
    let scene = Scene::new();
    let ssh = ssh_program().expect("OpenSSH on this computer");
    let keygen = ssh_keygen(&ssh).expect("ssh-keygen on this computer");
    assert_ok(&ensure(&scene.store(), &ssh));
    let key = current_key(&scene.store()).unwrap().expect("a key");
    assert_opens_only_with_its_passphrase(&keygen, &key);
}

/// The private half that the passphrase opens is the one of the public line.
fn assert_opens_only_with_its_passphrase(keygen: &Path, key: &PeerKey) {
    let public_with = |passphrase: &str| {
        Command::new(keygen)
            .args(["-y", "-P", passphrase, "-f"])
            .arg(&key.path)
            .stdin(Stdio::null())
            .output()
            .expect("run ssh-keygen")
    };
    assert!(!public_with("").status.success());
    let passphrase = key.passphrase.as_ref().expect("a passphrase");
    let opened = public_with(passphrase.expose());
    assert_ok(&opened);
    let line = String::from_utf8(opened.stdout).expect("a public line");
    let body = |line: &str| line.split_whitespace().nth(1).map(str::to_owned);
    assert_eq!(body(&line), body(&key.public_line));
}
