//! The daemon runs `ralphy host refresh-token` for a peer that refuses its token, and dials
//! again with the token that the flow saved. The same program stands in for `ssh`, which
//! stays open, and for `ralphy`, which ends.

use ralphy_daemon::{identity, release};

use super::fleet::serve_peer;
use super::key_replacement::{request, start};
use super::*;

const REFUSES_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC5";

fn readings(log: &Path) -> usize {
    let asks = format!("host refresh-token --json -- {REFUSES_ID}");
    lines(log).iter().filter(|line| **line == asks).count()
}

#[tokio::test]
async fn a_refused_token_is_read_again_and_dialed_with_no_restart() {
    let _serial = SERIAL.lock().await;
    let fx = setup(30_000);
    // The `ralphy` stand-in fails: the host is not reached.
    std::env::set_var("RALPHY_TEST_EXIT_UNLESS_ARGV", "-N -L");
    let program = std::env::var_os("RALPHY_DAEMON_SSH_OVERRIDE").expect("the stand-in");
    std::env::set_var("RALPHY_EXE_OVERRIDE", program);
    let (peer_port, serving, _peer_store) = serve_peer(REFUSES_ID).await;

    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("store");
    let mut host = descriptor(REFUSES_ID, peer_port, Some(spec(peer_port)));
    host.token = "the token before".to_owned();
    peer::write_descriptor(&store, &host).unwrap();
    identity::baptize(&store.join("daemon.toml"), "anvil".into(), "🐙".into()).unwrap();
    release::set_watch_disabled_in(&store, true).unwrap();

    let log = fx.argv_log.clone();
    let folder = root.path().to_owned();
    tokio::task::spawn_blocking(move || {
        let (daemon, port) = start(&folder, &store);
        let fleet = request(port, "GET /api/fleet");
        assert!(fleet.contains(r#""state":"unauthorized""#), "{fleet}");
        let deadline = Instant::now() + Duration::from_secs(20);
        while readings(&log) == 0 {
            assert!(Instant::now() < deadline, "no reading started");
            std::thread::sleep(Duration::from_millis(50));
        }
        // What the flow does on its own.
        assert!(peer::replace_token(&store, &host, "peer-token").unwrap());
        let fleet = request(port, "GET /api/fleet");
        assert!(fleet.contains(r#""state":"reachable""#), "{fleet}");
        let stopped = request(port, "POST /api/daemon/stop");
        assert!(stopped.starts_with("HTTP/1.1 202"), "{stopped}");
        daemon.join().unwrap().expect("a clean stop");
    })
    .await
    .unwrap();
    serving.abort();
}
