//! A tunnel that uses the peer key, against `ssh_test_child` standing in for
//! `ssh`, `ssh-keygen` and the askpass program.

use std::process::Command;

use ralphy_daemon::peer::askpass::KeyRefused;
use ralphy_daemon::peer::client::{classify_tunnel, with_lost};
use ralphy_daemon::peer::key::{current_key, PeerKey};
use ralphy_daemon::peer::tunnel::{Ensured, Lost};

use super::*;

const CHILD: &str = env!("CARGO_BIN_EXE_ssh_test_child");

struct Scene {
    root: tempfile::TempDir,
}

impl Scene {
    /// A sealed store with a peer key, and a fake `ssh` that ends after it asked.
    fn new() -> Scene {
        let root = tempfile::tempdir().expect("a temp folder");
        let scene = Scene { root };
        std::fs::create_dir(scene.bin()).expect("a folder");
        for name in ["ssh", "ssh-keygen"] {
            std::fs::copy(CHILD, scene.program(name)).expect("copy the fake");
        }
        ralphy_daemon::sealed::ensure_store_key(&scene.store()).expect("a store key");
        scene.make_key();
        std::env::set_var("RALPHY_DAEMON_DIR", scene.store());
        std::env::set_var("RALPHY_DAEMON_SSH_OVERRIDE", scene.program("ssh"));
        std::env::set_var("RALPHY_EXE_OVERRIDE", CHILD);
        scene
    }

    fn bin(&self) -> PathBuf {
        self.root.path().join("bin")
    }

    fn store(&self) -> PathBuf {
        self.root.path().join("store")
    }

    fn program(&self, name: &str) -> PathBuf {
        self.bin()
            .join(name)
            .with_extension(std::env::consts::EXE_EXTENSION)
    }

    /// Gets the peer key as `ralphy host add` does.
    fn make_key(&self) {
        let made = Command::new(CHILD)
            .arg(self.store())
            .arg(self.program("ssh"))
            .output()
            .expect("run the helper");
        assert!(made.status.success(), "{made:?}");
    }

    fn key(&self) -> PeerKey {
        current_key(&self.store())
            .expect("the store")
            .expect("a key")
    }

    /// What each `ssh` had as its key file and got as the passphrase.
    fn asked(&self, n: usize) -> Vec<String> {
        wait_lines(&self.bin().join("ssh.log"), n)
    }
}

fn answered(key: &PeerKey) -> String {
    let passphrase = key.passphrase.as_ref().expect("a passphrase");
    format!("{} {}", key.path.display(), passphrase.expose())
}

fn passphrase_file(key: &PeerKey) -> PathBuf {
    let mut file = key.path.clone().into_os_string();
    file.push(".passphrase");
    file.into()
}

fn marked(local_port: u16) -> TunnelSpec {
    TunnelSpec {
        uses_peer_key: true,
        ..spec(local_port)
    }
}

/// Start the `ssh` of "mac" and wait until it ends.
fn run_once(tunnels: &Tunnels) {
    assert_eq!(
        tunnels.wake("mac", &marked(7406)).expect("an ssh"),
        Ensured::Started
    );
    wait_dead(tunnels, "mac");
}

#[tokio::test]
async fn a_reconnect_reads_no_store_file() {
    let _serial = SERIAL.lock().await;
    let scene = Scene::new();
    let key = answered(&scene.key());
    let tunnels = Tunnels::new();
    tunnels.open_peer_key(&scene.store()).unwrap();
    std::fs::remove_dir_all(scene.store()).unwrap();
    run_once(&tunnels);
    run_once(&tunnels);
    assert_eq!(scene.asked(2), [key.clone(), key]);
}

/// The passphrase file is gone, so `ralphy host add` makes a new key.
#[tokio::test]
async fn a_key_made_while_the_daemon_runs_is_used() {
    let _serial = SERIAL.lock().await;
    let scene = Scene::new();
    let first = scene.key();
    let tunnels = Tunnels::new();
    run_once(&tunnels);
    std::fs::remove_file(passphrase_file(&first)).unwrap();
    scene.make_key();
    let second = scene.key();
    assert_ne!(second.path, first.path);
    run_once(&tunnels);
    assert_eq!(scene.asked(2), [answered(&first), answered(&second)]);
}

#[tokio::test]
async fn a_refused_passphrase_is_named() {
    let _serial = SERIAL.lock().await;
    let scene = Scene::new();
    std::fs::write(scene.bin().join("mode"), "refuse").unwrap();
    let tunnels = Tunnels::new();
    run_once(&tunnels);
    run_once(&tunnels);
    let lost = tunnels.lost("mac");
    assert_eq!(lost, Some(Lost::PeerKey(KeyRefused::Passphrase)));
    let closed = classify_tunnel("svrapp", Ok(Ensured::Started), String::new(), None);
    let words = with_lost(closed, lost).diagnosis("Linux");
    assert!(
        words.contains("did not open with its passphrase"),
        "{words}"
    );

    // An end for another reason clears it.
    std::fs::write(scene.bin().join("mode"), "").unwrap();
    run_once(&tunnels);
    run_once(&tunnels);
    assert_eq!(tunnels.lost("mac"), None);
}

/// A host found by its name has two addresses to try, and the second one cannot
/// help a key that does not open.
#[tokio::test]
async fn a_refused_passphrase_is_named_for_a_host_found_by_name() {
    let _serial = SERIAL.lock().await;
    let scene = Scene::new();
    std::fs::write(scene.bin().join("mode"), "refuse").unwrap();
    let tunnels = Tunnels::new();
    let by_name = TunnelSpec {
        destination: "me@192.168.1.20".into(),
        ..marked(7409)
    };
    for _ in 0..3 {
        tunnels.wake("mac", &by_name).expect("an ssh");
        wait_dead(&tunnels, "mac");
    }
    let lost = tunnels.lost("mac");
    assert_eq!(lost, Some(Lost::PeerKey(KeyRefused::Passphrase)));
}

/// The pointer names a new key, and its passphrase does not open.
#[tokio::test]
async fn a_new_key_that_does_not_open_leaves_the_one_in_memory() {
    let _serial = SERIAL.lock().await;
    let scene = Scene::new();
    let first = scene.key();
    let tunnels = Tunnels::new();
    tunnels.open_peer_key(&scene.store()).unwrap();
    std::fs::remove_file(passphrase_file(&first)).unwrap();
    scene.make_key();
    std::fs::write(passphrase_file(&scene.key()), b"RALPHY-SEALED 1\n").unwrap();
    run_once(&tunnels);
    assert_eq!(scene.asked(1), [answered(&first)]);
}

#[tokio::test]
async fn a_closed_passphrase_stops_only_the_tunnels_that_use_it() {
    let _serial = SERIAL.lock().await;
    let scene = Scene::new();
    std::fs::write(passphrase_file(&scene.key()), b"RALPHY-SEALED 1\n").unwrap();
    let tunnels = Tunnels::new();
    let why = tunnels.open_peer_key(&scene.store()).unwrap_err();
    assert!(format!("{why:#}").contains("does not open"), "{why:#}");
    let me = SelfRef {
        port: 7399,
        daemon_id: "01LOCAL",
    };
    let peers = [
        descriptor("01MARKED", 7407, Some(marked(7407))),
        descriptor("01OWN", 7408, Some(spec(7408))),
    ];
    tunnels.ensure_all(&peers, me);
    assert_eq!(scene.asked(1), ["no key file"]);
    let why = tunnels.ensure("01MARKED", &marked(7407)).unwrap_err();
    assert!(format!("{why:#}").contains("does not open"), "{why:#}");
}
