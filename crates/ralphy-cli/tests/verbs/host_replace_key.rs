//! `ralphy host replace-key` against `host_ssh_test_child` in place of `ssh`, with the
//! real `ssh-keygen` of this computer.

use std::path::Path;

use ralphy_daemon::peer::key::{current_key_path, current_public_line};
use ralphy_daemon::peer::{paired_descriptor, write_descriptor};

use super::host_peer_key::{description, make_key};

const OLD_LINE: &str = "ssh-ed25519 BODY ralphy-peer@test\n";

struct Scene {
    root: tempfile::TempDir,
}

impl Scene {
    /// A store whose peer key signs in to one host.
    fn new() -> Scene {
        let scene = Scene {
            root: tempfile::tempdir().expect("a temp folder"),
        };
        for folder in ["s", "bin"] {
            std::fs::create_dir(scene.root.path().join(folder)).expect("a folder");
        }
        make_key(&scene.store());
        let paired = description(Some("host-tok"));
        let mut host = paired_descriptor(&paired, "svrapp", 7402, None).expect("a host");
        host.tunnel.as_mut().expect("a tunnel").uses_peer_key = true;
        write_descriptor(&scene.store(), &host).expect("the host");
        std::fs::copy(env!("CARGO_BIN_EXE_host_ssh_test_child"), scene.ssh()).expect("the fake");
        scene.answers(OLD_LINE, "authorized_keys");
        scene
    }

    /// The host has the keys file `keys`, and does only the changes of it that have `changes`.
    fn answers(&self, keys: &str, changes: &str) {
        let answers = serde_json::json!([
            ["uname -s", "Linux\n"],
            ["cat .ssh/authorized_keys", keys],
            [changes, ""],
        ]);
        std::fs::write(self.beside_ssh("answers.json"), answers.to_string()).expect("answers");
    }

    // A short name: `ssh` cuts a long path of a key in its question.
    fn store(&self) -> std::path::PathBuf {
        self.root.path().join("s")
    }

    fn beside_ssh(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join("bin").join(name)
    }

    fn ssh(&self) -> std::path::PathBuf {
        let extension = std::env::consts::EXE_EXTENSION;
        self.beside_ssh("ssh").with_extension(extension)
    }

    /// What one run prints.
    fn run(&self, args: &[&str]) -> String {
        let out = crate::support::ralphy_command()
            .args(["host", "replace-key"])
            .args(args)
            .env("RALPHY_DAEMON_DIR", self.store())
            .env("RALPHY_DAEMON_SSH_OVERRIDE", self.ssh())
            .env("RALPHY_RELEASE_OFFLINE", "1")
            .env("HOME", self.root.path())
            .env("USERPROFILE", self.root.path())
            .output()
            .expect("running ralphy host replace-key");
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).expect("text")
    }

    /// Each argv of `ssh` with the key file `key`.
    fn signed_in_with(&self, key: &Path) -> Vec<String> {
        let log = std::fs::read_to_string(self.beside_ssh("args.log")).unwrap_or_default();
        let key = format!("-i {} ", key.display());
        log.lines()
            .filter(|line| line.contains(&key))
            .map(str::to_owned)
            .collect()
    }
}

/// The host signs in each `ssh`, and at first with another key than the new one.
#[test]
fn only_a_sign_in_with_the_new_key_puts_it_in_use() {
    let scene = Scene::new();
    let store = scene.store();
    let old = current_public_line(&store).expect("the key");
    scene.run(&["--continue"]);
    assert!(
        !scene.beside_ssh("args.log").exists(),
        "nothing to continue"
    );

    let another = scene.beside_ssh("another-key");
    std::fs::write(&another, "").expect("a file");
    let said = scene.run(&[]);
    assert!(said.contains("another key signed in"), "{said}");
    assert_eq!(current_public_line(&store).expect("the key"), old);

    std::fs::remove_file(&another).expect("deleting a file");
    let said = scene.run(&["--continue"]);
    assert!(said.contains("is in use"), "{said}");
    assert_ne!(current_public_line(&store).expect("the key"), old);

    // The first one is the proof of the first run, and the next one of the second run.
    let new = current_key_path(&store).expect("a key").expect("a key");
    let argv = scene.signed_in_with(&new);
    for proof in argv.iter().take(2) {
        for option in ["ControlPath=none", "IdentityAgent=none"] {
            assert!(proof.contains(option), "{proof}");
        }
    }
    assert!(
        argv.len() > 2,
        "then it signs in for the next step: {argv:?}"
    );
}

/// No line of the old key is in the keys file, so the host itself is asked.
#[test]
fn an_old_key_is_gone_only_when_the_host_refuses_it() {
    let scene = Scene::new();
    // The removal of the old line fails.
    scene.answers(OLD_LINE, "$t\" >> $k");
    let said = scene.run(&[]);
    assert!(said.contains("could not remove a line"), "{said}");
    scene.answers("", "no change");
    let offer = "debug1: Offering public key: /tmp/x/ralphy-replaced-key.pub ED25519 explicit\n";
    let accepts = "debug1: Server accepts key: /tmp/x/ralphy-replaced-key.pub ED25519 explicit\n";
    let refuses = "debug1: Authentications that can continue: publickey\n";
    for (answer, says) in [
        (accepts, "still accepts the old SSH key"),
        ("Connection reset by 10.0.0.7 port 22\n", "did not say"),
        (refuses, ""),
    ] {
        std::fs::write(scene.beside_ssh("offer.txt"), format!("{offer}{answer}")).expect("a log");
        let said = scene.run(&["--continue"]);
        assert!(said.contains(says), "{answer}: {said}");
        let waits = said.contains("can still have the old key line");
        assert_eq!(waits, answer != refuses, "{answer}: {said}");
    }

    let offered = std::fs::read_to_string(scene.beside_ssh("offered.log")).expect("a log");
    assert_eq!(offered, "ssh-ed25519 BODY ralphy-peer\n".repeat(3));
    let log = std::fs::read_to_string(scene.beside_ssh("args.log")).expect("a log");
    let offers: Vec<_> = log.lines().filter(|l| l.ends_with(" exit")).collect();
    assert_eq!(offers.len(), 3, "{log}");
    for option in [
        "ralphy-replaced-key.pub",
        "IdentitiesOnly=yes",
        "IdentityAgent=none",
        "ControlPath=none",
        "PreferredAuthentications=publickey",
        "LogLevel=DEBUG1",
    ] {
        assert!(offers[0].contains(option), "{option}: {}", offers[0]);
    }
}
