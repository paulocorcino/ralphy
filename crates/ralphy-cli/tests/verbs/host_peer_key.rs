//! `ralphy host add` with the peer key, against `host_ssh_test_child` in place
//! of `ssh`: each `ssh` of the flow, and the one of its tunnel probe, gets the
//! key in use and its passphrase.

use std::path::Path;

use ralphy_daemon::peer::key::{ensure_peer_key, key_path_in, NewKey, PeerKey};
use ralphy_daemon::peer::{DaemonDescription, PEER_PROTOCOL_VERSION};

/// The header of an encrypted key, and no key.
const ENCRYPTED: &str = "b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0\
     AAAAAAAAAAEAAAADBODYAAAABnNlYWxlZA==";

const PROBE: &str = "--- host\nsvrapp\n--- uid\n1000\n--- user\nme\n--- arch\nx86_64\n\
                     --- linger\nLinger=yes\n--- git\ngit version 2.43.0\n\
                     --- gh\ngh version 2.40.0\n";

pub(crate) fn make_key(store: &Path) -> PeerKey {
    let write = |key: &NewKey<'_>| {
        let label = "OPENSSH PRIVATE KEY";
        let private = format!("-----BEGIN {label}-----\n{ENCRYPTED}\n-----END {label}-----\n");
        std::fs::write(key.path, private)?;
        std::fs::write(
            format!("{}.pub", key.path.display()),
            "ssh-ed25519 BODY ralphy-peer@test\n",
        )?;
        Ok(())
    };
    ensure_peer_key(store, write).expect("a peer key")
}

pub(crate) fn description(token: Option<&str>) -> DaemonDescription {
    DaemonDescription {
        daemon_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FC0".to_owned()),
        name: Some("svrapp".to_owned()),
        avatar: Some("🐙".to_owned()),
        environment: "Linux".to_owned(),
        os: "linux".to_owned(),
        port: 7257,
        protocol_version: PEER_PROTOCOL_VERSION,
        require_token: true,
        autostart: true,
        running: true,
        open_consoles: Some(0),
        socket: Some("/home/me/.ralphy/daemon.sock".to_owned()),
        token: token.map(str::to_owned),
    }
}

fn json(description: &DaemonDescription) -> String {
    serde_json::to_string(description).expect("a description")
}

/// The operator names the file of an older generation, as a page that was open
/// during an update does.
#[test]
fn every_ssh_of_host_add_gets_the_passphrase_of_the_key_in_use() {
    let root = tempfile::tempdir().expect("a temp folder");
    let (store, bin) = (root.path().join("store"), root.path().join("bin"));
    for folder in [&store, &bin] {
        std::fs::create_dir(folder).expect("a folder");
    }
    let key = make_key(&store);
    // With no port of its own the command asks the daemon on the default port,
    // which can be the one of the person who runs this test.
    let holder = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
    let port = holder.local_addr().expect("local addr").port();
    drop(holder);
    ralphy_daemon::listen::store_port(&store.join("daemon.toml"), port).expect("the port");
    let ssh = bin
        .join("ssh")
        .with_extension(std::env::consts::EXE_EXTENSION);
    std::fs::copy(env!("CARGO_BIN_EXE_host_ssh_test_child"), &ssh).expect("copy the fake");
    let answers = serde_json::json!([
        ["uname -s", "Linux\n"],
        ["--- uid", PROBE],
        [
            "describe --with-token",
            json(&description(Some("host-tok")))
        ],
        ["describe", json(&description(None))],
        ["doctor --json", "{}"],
        ["daemon restart", ""],
    ]);
    std::fs::write(bin.join("answers.json"), answers.to_string()).expect("the answers");

    let out = crate::support::ralphy_command()
        .args(["host", "add", "svrapp", "--identity"])
        .arg(key_path_in(&store))
        .env("RALPHY_DAEMON_DIR", &store)
        .env("RALPHY_DAEMON_SSH_OVERRIDE", &ssh)
        .env("RALPHY_RELEASE_OFFLINE", "1")
        .env("HOME", root.path())
        .env("USERPROFILE", root.path())
        .output()
        .expect("running ralphy host add");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("the tunnel closed"), "{out:?}");

    let log = std::fs::read_to_string(bin.join("ssh.log")).expect("the log of ssh");
    let passphrase = key.passphrase.as_ref().expect("a passphrase").expose();
    let answered = |what: &str| format!("{what} {} {passphrase}", key.path.display());
    let (commands, tunnels): (Vec<_>, Vec<_>) = log.lines().partition(|l| l.starts_with("command"));
    assert!(commands.len() >= 4, "{log}");
    for line in commands {
        assert_eq!(line, answered("command"));
    }
    // The socket of the host, then its port.
    assert_eq!(tunnels, [answered("tunnel"), answered("tunnel")]);
}
