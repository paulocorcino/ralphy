//! `ralphy doctor` end to end: on a computer with none of the tools, the real
//! binary prints its report, exits 1, and prints no second error line under
//! it. The install scripts end on this report.

fn doctor(args: &[&str]) -> (Option<i32>, String, String) {
    let empty = tempfile::tempdir().expect("an empty folder");
    let out = crate::support::ralphy_command()
        .arg("doctor")
        .args(args)
        // No tool on PATH, and a home with no `~/.local/bin` to fall back on.
        .env("PATH", empty.path())
        .env("HOME", empty.path())
        .env("USERPROFILE", empty.path())
        // The `agy` locator looks in `%LOCALAPPDATA%\agy\bin` before `PATH`.
        .env("LOCALAPPDATA", empty.path())
        // A scratch store: it has no `telegram.toml`, so doctor reads no bot,
        // and no daemon of the developer answers.
        .env("RALPHY_DAEMON_DIR", empty.path())
        .output()
        .expect("running ralphy doctor");
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_missing_tool_exits_1_under_one_report() {
    let (code, stdout, stderr) = doctor(&[]);
    assert_eq!(code, Some(1), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("[miss] git:"), "{stdout}");
    assert!(stdout.contains("agent CLI: none found"), "{stdout}");
    assert!(stdout.contains("required tool(s) missing"), "{stdout}");
    assert!(!stderr.contains("Error:"), "a second error line: {stderr}");
}

#[test]
fn the_json_report_exits_1_too() {
    let (code, stdout, stderr) = doctor(&["--json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    let report: serde_json::Value = serde_json::from_str(stdout.trim()).expect("one JSON line");
    let git = &report["tools"][0];
    assert_eq!(git["tool"], "git");
    assert_eq!(git["ok"], false);
    assert!(!stderr.contains("Error:"), "{stderr}");
}

/// A daemon that asks for no login: it counts the requests that came with a bearer, and says
/// that one more secret does not open.
fn open_daemon(token_line: String) -> (u16, std::sync::mpsc::Receiver<bool>) {
    use std::io::{BufRead, BufReader, Write};

    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
    let port = listener.local_addr().expect("local addr").port();
    let (seen, bearers) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(mut socket) = socket else { return };
            let lines = BufReader::new(socket.try_clone().expect("a second handle")).lines();
            let request: Vec<String> = lines
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect();
            // `doctor` first opens a connection only to see whether a daemon answers.
            let Some(first) = request.first() else {
                continue;
            };
            let sent = |line: &String| line.to_ascii_lowercase().starts_with("authorization:");
            let had_one = request.iter().any(sent);
            let body = if first.contains("/api/security/state") {
                serde_json::json!({ "secrets_closed": [token_line, "The device key is away."] })
            } else {
                serde_json::json!({})
            }
            .to_string();
            let length = body.len();
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {length}\
                 \r\nConnection: close\r\n\r\n{body}"
            );
            let answered = socket.write_all(reply.as_bytes()).is_ok();
            if seen.send(had_one).is_err() || !answered {
                return;
            }
        }
    });
    (port, bearers)
}

/// The warnings `name` that `doctor` prints for `store`, asking a daemon on `port`.
fn warnings(name: &str, store: &std::path::Path, port: u16) -> Vec<String> {
    std::fs::write(store.join("daemon.toml"), format!("port = {port}\n")).expect("the port");
    let empty = tempfile::tempdir().expect("an empty folder");
    let out = crate::support::ralphy_command()
        .arg("doctor")
        .env("PATH", empty.path())
        .env("HOME", empty.path())
        .env("USERPROFILE", empty.path())
        .env("LOCALAPPDATA", empty.path())
        .env("RALPHY_DAEMON_DIR", store)
        .env_remove("RALPHY_DAEMON_TOKEN")
        .output()
        .expect("running ralphy doctor");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let mark = format!("[warn] {name}: ");
    let lines = stdout.lines().filter_map(|line| line.strip_prefix(&mark));
    lines.map(str::to_owned).collect()
}

/// A port that no daemon answers on.
fn nobody() -> u16 {
    let holder = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
    holder.local_addr().expect("local addr").port()
}

/// The first sealing leaves it in clear when it cannot encrypt it.
#[test]
fn doctor_names_a_peer_key_with_no_passphrase() {
    const PLAIN: &str =
        "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAABFBFRVIAAAAIcHJpdmF0ZSE=";
    let store = tempfile::tempdir().expect("a scratch store");
    std::fs::create_dir(store.path().join("ssh")).expect("the key folder");
    let label = "OPENSSH PRIVATE KEY";
    let key = format!("-----BEGIN {label}-----\n{PLAIN}\n-----END {label}-----\n");
    std::fs::write(store.path().join("ssh").join("peer_ed25519"), key).expect("a key");
    let lines = || warnings("secret that is not sealed", store.path(), nobody());
    assert_eq!(lines(), [""; 0], "the first sealing did not run yet");
    ralphy_daemon::sealed::ensure_store_key(store.path()).expect("a store key");
    let lines = lines();
    let [line] = lines.as_slice() else {
        panic!("one line: {lines:?}");
    };
    assert!(
        line.starts_with("The SSH key of Ralphy has no passphrase: "),
        "{line}"
    );
}

/// The daemon needs no login secret here, and refuses to start with these where it does.
#[test]
fn doctor_names_each_login_secret_that_does_not_open_and_asks_with_none() {
    use ralphy_daemon::sealed::{ensure_store_key, Secret};

    let store = tempfile::tempdir().expect("a scratch store");
    ensure_store_key(store.path()).expect("a store key");
    for secret in [Secret::DaemonToken, Secret::TotpSeed, Secret::PasswordHash] {
        std::fs::write(secret.path_in(store.path()), b"RALPHY-SEALED 1\n").expect("a damaged file");
    }
    let token =
        "The daemon token does not open: its file is damaged, or it is the file of another \
                 secret. Stop the daemon, delete the file daemon-token in the Ralphy store, and \
                 start it again.";

    let closed = |port| warnings("secret that does not open", store.path(), port);
    let login = closed(nobody());
    let [first, seed, password] = login.as_slice() else {
        panic!("one line for each login secret: {login:?}");
    };
    assert_eq!(first, token);
    assert!(
        seed.starts_with("The authenticator seed does not open: "),
        "{seed}"
    );
    assert!(
        password.starts_with("The login password does not open: "),
        "{password}"
    );

    let (port, bearers) = open_daemon(token.to_owned());
    #[cfg(unix)]
    let _socket = hold_the_socket(store.path());
    let lines = closed(port);
    let told = [token, seed, password, "The device key is away."];
    assert_eq!(lines, told, "a daemon");
    let sent: Vec<bool> = bearers.try_iter().collect();
    assert!(
        !sent.is_empty() && sent.iter().all(|had_one| !had_one),
        "{sent:?}"
    );
}

/// The socket of `store`, held open: on Unix it says that the daemon of the store runs.
#[cfg(unix)]
fn hold_the_socket(store: &std::path::Path) -> Option<std::os::unix::net::UnixListener> {
    let store = std::fs::canonicalize(store).expect("the store");
    let path = ralphy_daemon::socket::socket_path(&store);
    ralphy_daemon::socket::fits(&path)
        .then(|| std::os::unix::net::UnixListener::bind(path).expect("the socket"))
}
