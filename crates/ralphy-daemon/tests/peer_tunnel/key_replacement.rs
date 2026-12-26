//! The daemon runs `ralphy host replace-key` for the hosts that wait. The same
//! program stands in for `ssh`, which stays open, and for `ralphy`, which ends.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};

use ralphy_daemon::{identity, release, DaemonConfig};

use super::fleet::serve_peer;
use super::*;

const WAITS_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC4";
const NEW_KEY: &str = "0011223344556677";

/// A store whose new key is in use, and whose host still has the old line.
fn store_that_waits(root: &Path, peer_port: u16) -> PathBuf {
    let store = root.join("store");
    std::fs::create_dir_all(store.join("ssh")).expect("a folder");
    let pointer = serde_json::json!({ "version": 1, "current": NEW_KEY });
    let record = serde_json::json!({
        "version": 1,
        "new": NEW_KEY,
        "hosts": {
            WAITS_ID: { "name": "svrapp", "proven": 0, "old_line_removed": false },
        },
        "old_bodies": [{ "body": "UEVFUg==", "hosts": [] }],
    });
    for (name, json) in [
        ("peer-key.json", pointer),
        ("peer-key-replacement.json", record),
    ] {
        std::fs::write(store.join("ssh").join(name), json.to_string()).expect("a file");
    }
    let host = descriptor(WAITS_ID, peer_port, Some(spec(peer_port)));
    peer::write_descriptor(&store, &host).expect("a host");
    identity::baptize(&store.join("daemon.toml"), "anvil".into(), "🐙".into()).expect("a name");
    release::set_watch_disabled_in(&store, true).expect("turning the release watch off");
    store
}

/// Starts a daemon on `store`; it gives its port once it is announced.
pub(super) fn start(
    root: &Path,
    store: &Path,
) -> (std::thread::JoinHandle<anyhow::Result<()>>, u16) {
    let (announced, nothing) = (root.join("announced"), root.join("nothing"));
    std::fs::create_dir_all(&nothing).expect("a folder");
    std::env::set_var("RALPHY_DAEMON_DIR", store);
    // Nothing reads or writes the operator's home, and no program is found.
    for name in ["USERPROFILE", "HOME", "PATH"] {
        std::env::set_var(name, &nothing);
    }
    let config = DaemonConfig {
        port: 0,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        allowed_hosts: Vec::new(),
        peer_stores: vec![announced.clone()],
        cloud_storage: None,
        tokens_in_settings: Vec::new(),
    };
    // The `ssh` stand-in lives longer than this test, and must not hold its output.
    ralphy_proc_util::keep_std_handles_from_children();
    let daemon = std::thread::spawn(move || ralphy_daemon::run(config));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(found) = peer::read_store(&announced.join("peers")).0.first() {
            return (daemon, found.port);
        }
        assert!(!daemon.is_finished(), "the daemon ended at its start");
        assert!(Instant::now() < deadline, "the daemon announced no port");
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub(super) fn request(port: u16, line: &str) -> String {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).expect("connecting to the daemon");
    let request = format!(
        "{line} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\n\
         Connection: close\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).expect("a request");
    let mut reply = String::new();
    socket.read_to_string(&mut reply).expect("a reply");
    reply
}

/// The runs in `log`, once it has `n` of them. It calls `again` before each look.
fn wait_runs(log: &Path, n: usize, again: impl Fn()) -> usize {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        again();
        let runs = lines(log);
        let runs = runs
            .iter()
            .filter(|l| *l == "host replace-key --continue")
            .count();
        if runs >= n || Instant::now() > deadline {
            return runs;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn a_tunnel_that_opens_retries_its_host() {
    let _serial = SERIAL.lock().await;
    let fx = setup(30_000);
    std::env::set_var("RALPHY_TEST_EXIT_UNLESS_ARGV", "-N -L");
    let program = std::env::var_os("RALPHY_DAEMON_SSH_OVERRIDE").expect("the stand-in");
    std::env::set_var("RALPHY_EXE_OVERRIDE", program);
    let (peer_port, serving, _peer_store) = serve_peer(WAITS_ID).await;

    let root = tempfile::tempdir().unwrap();
    let store = store_that_waits(root.path(), peer_port);
    let log = fx.argv_log.clone();
    let folder = root.path().to_owned();
    tokio::task::spawn_blocking(move || {
        let (daemon, port) = start(&folder, &store);
        let ask_the_fleet = || {
            let fleet = request(port, "GET /api/fleet");
            assert!(fleet.contains(r#""state":"reachable""#), "{fleet}");
        };
        assert!(wait_runs(&log, 1, || ()) >= 1, "the start runs it");
        // Here the port of the peer answers with no tunnel, and only an answer after the
        // start of its `ssh` counts, so one request can come too early.
        assert_eq!(wait_runs(&log, 2, ask_the_fleet), 2, "the tunnel came up");
        (0..3).for_each(|_| ask_the_fleet());
        // Kept: it gives a wrong extra run time to start; nothing marks its absence.
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(
            wait_runs(&log, 0, || ()),
            2,
            "the same tunnel answered again"
        );
        let stopped = request(port, "POST /api/daemon/stop");
        assert!(stopped.starts_with("HTTP/1.1 202"), "{stopped}");
        daemon.join().unwrap().expect("a clean stop");
    })
    .await
    .unwrap();
    serving.abort();
}
