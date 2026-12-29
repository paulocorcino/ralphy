//! A daemon that starts on a store of plain secrets seals them, and the browser that was signed
//! in before stays signed in: at that start, and at the next one (ADR-0109 D6).
//!
//! The variables of a test are process-global: nextest runs each test in its own process.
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
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ralphy_daemon::cookie::{self, Claims, CookieNames, LoginId, SessionKind};
use ralphy_daemon::update_record::{Before, UpdateRecord, UpdateResult, Writer};
use ralphy_daemon::{auth, identity, peer, release, totp, DaemonConfig};

const TOKEN: &str = "the-token-of-an-older-version";
const START_WAIT: Duration = Duration::from_secs(30);

/// Makes the folders of a daemon in `root` and sets the environment for it: its store, and the
/// folder where it announces its port.
fn set_up(root: &Path) -> (PathBuf, PathBuf) {
    let (store, announced) = (root.join("store"), root.join("announced"));
    let nothing = root.join("nothing");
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
    (store, announced)
}

#[test]
fn the_session_survives_the_first_sealing() {
    let root = tempfile::tempdir().expect("a temporary folder");
    let (store, announced) = set_up(root.path());

    // The store as an older version left it, with the login on.
    let (token, seed) = (auth::token_path_in(&store), totp::seed_path_in(&store));
    auth::save_token_to(TOKEN, &token).expect("the token");
    totp::save_seed_to(&totp::generate_seed(), &seed).expect("the seed");
    auth::set_require_login_in(&store, true).expect("the login");
    let toml = store.join("daemon.toml");
    let id = identity::baptize(&toml, "plain".to_owned(), "🦊".to_owned()).expect("an identity");
    assert_eq!(std::fs::read(&token).expect("the token"), TOKEN.as_bytes());
    let mut cookie = old_cookie(&id.id.to_string());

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
        // The daemon replaces its token once, at the first start: the browser keeps the cookie
        // of that reply.
        if let Some(new) = cookie_set_by(&signed_in) {
            cookie = new;
        }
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
        // Only a daemon on Windows says where its binary is, for the daemons in WSL.
        let offered = store.join("peers/windows-binary").exists();
        assert_eq!(offered, cfg!(windows), "{start}");
    }
}

#[test]
fn the_token_that_the_operator_gave_is_not_replaced() {
    let root = tempfile::tempdir().expect("a temporary folder");
    let (store, announced) = set_up(root.path());
    let token = auth::token_path_in(&store);
    auth::save_token_to(TOKEN, &token).expect("the token");
    totp::save_seed_to(&totp::generate_seed(), &totp::seed_path_in(&store)).expect("the seed");
    auth::set_require_login_in(&store, true).expect("the login");
    let toml = store.join("daemon.toml");
    let id = identity::baptize(&toml, "given".to_owned(), "🦊".to_owned()).expect("an identity");
    std::env::set_var(auth::TOKEN_ENV, TOKEN);

    let daemon = start_daemon(&announced);
    let port = announced_port(&announced, &daemon);
    let cookie = old_cookie(&id.id.to_string());
    let signed_in = request(port, "GET /api/about", &cookie);
    assert!(signed_in.starts_with("HTTP/1.1 200"), "{signed_in}");
    let kept = auth::load_token_from(&token).expect("the token opens");
    assert_eq!(kept.as_deref(), Some(TOKEN));
    let stopped = request(port, "POST /api/daemon/stop", &cookie);
    assert!(stopped.starts_with("HTTP/1.1 202"), "{stopped}");
    daemon
        .join()
        .expect("the daemon does not panic")
        .expect("a clean stop");
}

/// The old binary cannot read a sealed secret, and it can still come back.
#[test]
fn the_first_sealing_waits_for_the_result_of_an_update() {
    let root = tempfile::tempdir().expect("a temporary folder");
    let (store, announced) = set_up(root.path());
    let (token, seed) = (auth::token_path_in(&store), totp::seed_path_in(&store));
    auth::save_token_to(TOKEN, &token).expect("the token");
    totp::save_seed_to(&totp::generate_seed(), &seed).expect("the seed");
    auth::set_require_login_in(&store, true).expect("the login");
    let toml = store.join("daemon.toml");
    let id = identity::baptize(&toml, "updated".to_owned(), "🦊".to_owned()).expect("an identity");
    let mut update = UpdateRecord {
        expected: ralphy_daemon::VERSION.to_owned(),
        before: Before {
            program: None,
            args: Vec::new(),
            autostart: false,
        },
        writer: Writer::this_process(),
        in_place: true,
        result: None,
    };
    update.write_in(&store).expect("the update record");
    let sealed = |file: &PathBuf| {
        let file = std::fs::read(file).expect("a secret");
        file.starts_with(b"RALPHY-SEALED 1\n")
    };

    let daemon = start_daemon(&announced);
    let port = announced_port(&announced, &daemon);
    let mut cookie = old_cookie(&id.id.to_string());
    let signed_in = request(port, "GET /api/about", &cookie);
    assert!(signed_in.starts_with("HTTP/1.1 200"), "{signed_in}");
    assert_eq!(std::fs::read(&token).expect("the token"), TOKEN.as_bytes());
    assert!(!sealed(&seed), "the seed is as the old version left it");

    update.result = Some(UpdateResult {
        healthy: true,
        why: None,
    });
    update.write_in(&store).expect("the result");
    let deadline = Instant::now() + START_WAIT;
    while !(sealed(&token) && sealed(&seed)) {
        assert!(Instant::now() < deadline, "the secrets are not sealed");
        // The daemon reads its secrets for each request while it seals them.
        let reply = request(port, "GET /api/about", &cookie);
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        cookie = cookie_set_by(&reply).unwrap_or(cookie);
    }
    let stopped = request(port, "POST /api/daemon/stop", &cookie);
    assert!(stopped.starts_with("HTTP/1.1 202"), "{stopped}");
    daemon
        .join()
        .expect("the daemon does not panic")
        .expect("a clean stop");
}

/// Nothing in the daemon opens this secret at its start, so only the look at the whole store
/// finds it, and only the attention tick gives it to the page.
#[test]
fn a_secret_that_does_not_open_is_in_the_attention_reply() {
    let root = tempfile::tempdir().expect("a temporary folder");
    let (store, announced) = set_up(root.path());
    // Only a daemon with an identity announces its port.
    identity::baptize(
        &store.join("daemon.toml"),
        "sealed".to_owned(),
        "🦊".to_owned(),
    )
    .expect("an identity");
    std::fs::create_dir(store.join("vaults")).expect("the key store");
    std::fs::write(store.join("vaults/a.old.identity"), b"RALPHY-SEALED 1\n")
        .expect("a damaged secret");

    let daemon = start_daemon(&announced);
    let port = announced_port(&announced, &daemon);
    let deadline = Instant::now() + START_WAIT;
    let wanted = r#""id":"secret:vault-identity:a:old""#;
    loop {
        let reply = request(port, "GET /api/attention", "");
        if reply.contains(wanted) {
            break;
        }
        assert!(Instant::now() < deadline, "no request in: {reply}");
        std::thread::sleep(Duration::from_millis(200));
    }
    let stopped = request(port, "POST /api/daemon/stop", "");
    assert!(stopped.starts_with("HTTP/1.1 202"), "{stopped}");
    daemon
        .join()
        .expect("the daemon does not panic")
        .expect("a clean stop");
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

/// The `Cookie` header that a browser sends after `reply`, when the reply sets the cookie.
fn cookie_set_by(reply: &str) -> Option<String> {
    let lines = &mut reply.lines();
    let set = lines.find_map(|line| line.strip_prefix("set-cookie: ralphy_session"))?;
    let value = set.split(';').next()?;
    Some(format!("Cookie: ralphy_session{value}\r\n"))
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
        tokens_in_settings: Vec::new(),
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
