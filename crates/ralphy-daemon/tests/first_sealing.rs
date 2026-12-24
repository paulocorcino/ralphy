//! A daemon that starts on a store of plain secrets seals them, and the browser that was signed
//! in before stays signed in: at that start, and at the next one (ADR-0109 D6).
//!
//! SOLE env-setter in its file: the variables are process-global, so this
//! test must be alone in its file (no intra-process race).
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "nextest runs each test in its own process, so a test may change its environment"
)]

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ralphy_daemon::cookie::{self, Claims, CookieNames, LoginId, SessionKind};
use ralphy_daemon::{auth, identity, peer, release, totp, DaemonConfig};

const TOKEN: &str = "the-token-of-an-older-version";
const START_WAIT: Duration = Duration::from_secs(30);

#[test]
fn the_session_survives_the_first_sealing() {
    let root = tempfile::tempdir().expect("a temporary folder");
    let (store, announced) = (root.path().join("store"), root.path().join("announced"));
    let nothing = root.path().join("nothing");
    for folder in [&store, &announced, &nothing] {
        std::fs::create_dir(folder).expect("a folder");
    }
    // Nothing reads or writes the operator's home, and no program of this machine is found.
    std::env::set_var("RALPHY_DAEMON_DIR", &store);
    std::env::set_var("USERPROFILE", &nothing);
    std::env::set_var("HOME", &nothing);
    std::env::set_var("PATH", &nothing);
    std::env::set_var("RALPHY_EXE_OVERRIDE", nothing.join("no-such-ralphy"));
    std::env::remove_var(auth::TOKEN_ENV);
    release::set_watch_disabled_in(&store, true).expect("turning the release watch off");

    // The store as an older version left it, with the login on.
    let (token, seed) = (auth::token_path_in(&store), totp::seed_path_in(&store));
    auth::save_token_to(TOKEN, &token).expect("the token");
    totp::save_seed_to(&totp::generate_seed(), &seed).expect("the seed");
    auth::set_require_login_in(&store, true).expect("the login");
    let toml = store.join("daemon.toml");
    let id = identity::baptize(&toml, "plain".to_owned(), "🦊".to_owned()).expect("an identity");
    assert_eq!(std::fs::read(&token).expect("the token"), TOKEN.as_bytes());
    let cookie = old_cookie(&id.id.to_string());

    for start in ["the first start", "the next start"] {
        let daemon = start_daemon(&announced);
        let port = announced_port(&announced, &daemon);
        let stranger = request(port, "GET /api/about", "");
        assert!(stranger.starts_with("HTTP/1.1 401"), "{start}: {stranger}");
        let signed_in = request(port, "GET /api/about", &cookie);
        assert!(
            signed_in.starts_with("HTTP/1.1 200"),
            "{start}: {signed_in}"
        );
        for file in [&token, &seed] {
            let file = std::fs::read(file).expect("a secret");
            assert!(file.starts_with(b"RALPHY-SEALED 1\n"), "{start}");
        }

        let stopped = request(port, "POST /api/daemon/stop", &cookie);
        assert!(stopped.starts_with("HTTP/1.1 202"), "{start}: {stopped}");
        daemon
            .join()
            .expect("the daemon does not panic")
            .expect("a clean stop");
    }
}

/// The `Cookie` header of a browser that signed in just before the upgrade.
fn old_cookie(daemon_id: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the system clock")
        .as_secs();
    let claims = Claims {
        iat: now,
        exp: now + cookie::SESSION_IDLE_TTL_SECS,
        kind: SessionKind::Standard,
        login: LoginId::mint(),
    };
    let name = CookieNames::for_daemon(Some(daemon_id)).session;
    format!("Cookie: {name}={}\r\n", cookie::sign(TOKEN, 0, &claims))
}

/// A daemon on a port that the system picks; it announces the port in the store `announced`.
fn start_daemon(announced: &Path) -> JoinHandle<anyhow::Result<()>> {
    let peers = announced.join("peers");
    if peers.exists() {
        std::fs::remove_dir_all(&peers).expect("forgetting the last port");
    }
    let config = DaemonConfig {
        port: 0,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        allowed_hosts: Vec::new(),
        peer_stores: vec![announced.to_path_buf()],
        cloud_storage: None,
    };
    std::thread::spawn(move || ralphy_daemon::run(config))
}

fn announced_port(announced: &Path, daemon: &JoinHandle<anyhow::Result<()>>) -> u16 {
    let deadline = Instant::now() + START_WAIT;
    loop {
        if let Some(found) = peer::read_store(&announced.join("peers")).0.first() {
            return found.port;
        }
        assert!(!daemon.is_finished(), "the daemon ended at its start");
        assert!(Instant::now() < deadline, "the daemon announced no port");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The reply to `line`, a method and a path, with the header lines `headers`.
fn request(port: u16, line: &str, headers: &str) -> String {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).expect("connecting to the daemon");
    let request = format!(
        "{line} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{headers}Content-Length: 0\r\n\
         Connection: close\r\n\r\n"
    );
    socket
        .write_all(request.as_bytes())
        .expect("sending the request");
    let mut reply = String::new();
    socket
        .read_to_string(&mut reply)
        .expect("reading the reply");
    reply
}
