//! The first start of `ralphy daemon` names the daemon and leaves a setup code,
//! and `ralphy daemon status` shows the setup link while the setup is pending.
//! Each test starts real daemons over its own temp store on `--port 0`, and
//! stops only the children it started, through their handles.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ralphy_daemon::{identity, setup};

const WAIT: Duration = Duration::from_secs(20);
pub(crate) const LISTENING: &str = "a `daemon listening` line within 20 s";

/// A foreground `ralphy daemon` with stdout and stderr piped, read to the end
/// by one thread each. The child is released when the test lets go of it.
pub(crate) struct Daemon {
    child: Option<Child>,
    lines: Receiver<String>,
    readers: Vec<JoinHandle<String>>,
}

fn read_all(pipe: impl Read + Send + 'static, lines: Sender<String>) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut all = String::new();
        // The test may stop listening once it has the port; the text is kept.
        let mut listened = true;
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            all.push_str(&line);
            all.push('\n');
            listened = listened && lines.send(line).is_ok();
        }
        all
    })
}

pub(crate) fn start(store: &Path) -> Daemon {
    start_on(store, 0)
}

/// A port that was free a moment ago: bound on loopback, then released.
fn free_port() -> u16 {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a free port");
    socket.local_addr().expect("the bound address").port()
}

fn start_on(store: &Path, port: u16) -> Daemon {
    let mut child = crate::support::ralphy_command()
        .args(["daemon", "--port", &port.to_string()])
        .env("RALPHY_DAEMON_DIR", store)
        .env("RALPHY_USAGE_DIR", store.join("usage"))
        .env("RALPHY_EVENTS_DIR", store.join("events"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ralphy daemon");
    let (tx, lines) = mpsc::channel();
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let readers = vec![read_all(stdout, tx.clone()), read_all(stderr, tx)];
    Daemon {
        child: Some(child),
        lines,
        readers,
    }
}

impl Daemon {
    /// The port of the `daemon listening` line, waited for up to [`WAIT`].
    pub(crate) fn port(&self) -> Option<u16> {
        let deadline = Instant::now() + WAIT;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Ok(line) = self.lines.recv_timeout(left) else {
                break;
            };
            if let Some(port) = listening_port(&line) {
                return Some(port);
            }
        }
        None
    }

    /// What the child wrote before it ended by itself with an error, waited for up to
    /// [`WAIT`].
    pub(crate) fn refusal(mut self) -> String {
        let child = self
            .child
            .as_mut()
            .expect("the child is here until the release");
        let deadline = Instant::now() + WAIT;
        let status = loop {
            if let Some(status) = child.try_wait().expect("asking for the exit status") {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "the daemon did not refuse to start"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        let output = self.release();
        assert!(!status.success(), "{output}");
        output
    }

    /// Stop the child, then return everything it wrote on stdout and stderr.
    pub(crate) fn release(mut self) -> String {
        if let Some(child) = self.child.take() {
            crate::support::release(child);
        }
        std::mem::take(&mut self.readers)
            .into_iter()
            .map(|r| r.join().expect("the pipe reader ends"))
            .collect()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            crate::support::release(child);
        }
    }
}

fn listening_port(line: &str) -> Option<u16> {
    if !line.contains("daemon listening") {
        return None;
    }
    let url = line.split("open http://").nth(1)?;
    let addr = url.split_whitespace().next()?;
    addr.rsplit(':').next()?.parse().ok()
}

pub(crate) fn get(port: u16, path: &str) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut reply = agent
        .get(&format!("http://127.0.0.1:{port}{path}"))
        .call()
        .expect("the daemon answers");
    let status = reply.status().as_u16();
    let body = reply.body_mut().read_to_string().expect("read the body");
    (status, body)
}

fn status_output(store: &Path) -> String {
    let out = crate::support::ralphy_command()
        .args(["daemon", "status"])
        .env("RALPHY_DAEMON_DIR", store)
        .stdin(Stdio::null())
        .output()
        .expect("spawn ralphy daemon status");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "status failed: {stdout}");
    stdout
}

fn stored_code(store: &Path) -> String {
    let code = std::fs::read_to_string(store.join("setup-code")).expect("read setup-code");
    code.trim().to_owned()
}

#[test]
fn a_first_start_serves_an_identity() {
    let store = tempfile::tempdir().unwrap();
    let daemon = start(store.path());
    let port = daemon.port().expect(LISTENING);
    let (status, body) = get(port, "/api/identity");
    let output = daemon.release();
    assert_eq!(status, 200, "body: {body}\noutput: {output}");
    let id = identity::load_from(&store.path().join("daemon.toml"))
        .expect("read daemon.toml")
        .expect("daemon.toml holds an identity");
    let view: serde_json::Value = serde_json::from_str(&body).expect("identity JSON");
    assert_eq!(view["name"], id.name.as_str(), "body: {body}");
}

#[test]
fn status_prints_the_setup_link_while_pending() {
    let store = tempfile::tempdir().unwrap();
    let daemon = start(store.path());
    daemon.port().expect(LISTENING);
    let stdout = status_output(store.path());
    daemon.release();
    let code = stored_code(store.path());
    let line = stdout
        .lines()
        .find(|l| l.contains("/#setup="))
        .unwrap_or_else(|| panic!("no setup link in: {stdout}"));
    assert!(line.contains(&code), "the link holds the code: {line}");
}

#[test]
fn status_prints_no_setup_link_after_the_setup_is_done() {
    let store = tempfile::tempdir().unwrap();
    setup::first_start(store.path(), "box").expect("first start");
    setup::finish(store.path()).expect("finish the setup");
    let stdout = status_output(store.path());
    assert!(stdout.lines().any(|l| l == "setup: done"), "{stdout}");
    assert!(!stdout.contains("#setup="), "{stdout}");
}

/// The status is needed the most when a secret does not open.
#[test]
fn status_names_each_secret_without_opening_it() {
    use ralphy_daemon::sealed::Secret;

    let store = tempfile::tempdir().unwrap();
    let secrets = [Secret::DaemonToken, Secret::TotpSeed, Secret::PasswordHash];
    let lines = |stdout: String| -> Vec<String> {
        let starts = ["access token: ", "totp: ", "password: ", "listener: http"];
        let wanted = |l: &&str| starts.iter().any(|start| l.starts_with(start));
        stdout.lines().filter(wanted).map(str::to_owned).collect()
    };
    let none = lines(status_output(store.path()));
    assert_eq!(none.len(), 4, "{none:?}");
    let expected = [
        "access token: not set",
        "totp: not enrolled",
        "password: not set",
    ];
    assert_eq!(none[..3], expected);
    for secret in secrets {
        std::fs::write(secret.path_in(store.path()), "RALPHY-SEALED 1\n").expect("a damaged file");
    }
    let closed = lines(status_output(store.path()));
    assert_eq!(closed.len(), 4, "{closed:?}");
    assert_eq!(
        closed[..3],
        ["access token: set", "totp: enrolled", "password: set"]
    );
}

/// Without this step at the start, every run in a repo with a token would send no event.
#[test]
fn the_daemon_moves_the_events_tokens_to_their_sealed_file() {
    use ralphy_daemon::sealed::{open_sealed, Secret};

    let store = tempfile::tempdir().unwrap();
    let settings = store.path().join("events.toml");
    let url = "[repos.\"o/r\"]\nurl = \"http://127.0.0.1:1/hook\"\n";
    std::fs::write(&settings, format!("{url}token = \"sekret\"\n")).expect("the old settings");
    let daemon = start(store.path());
    // It seals after it says that it listens, and before it answers.
    let (status, _) = get(daemon.port().expect(LISTENING), "/api/identity");
    let output = daemon.release();
    assert_eq!(status, 200, "{output}");
    let kept = std::fs::read_to_string(&settings).expect("the settings");
    assert_eq!(kept, url, "{output}");
    let sealed = std::fs::read(Secret::EventsTokens.path_in(store.path())).expect("the tokens");
    assert!(sealed.starts_with(b"RALPHY-SEALED"), "not sealed");
    let tokens = open_sealed(store.path(), &Secret::EventsTokens).expect("it opens");
    assert_eq!(
        tokens.expect("the tokens").as_slice(),
        br#"{"o/r":"sekret"}"#
    );
}

#[test]
fn the_daemon_output_never_holds_the_setup_code() {
    let store = tempfile::tempdir().unwrap();
    // A fixed port, so only the terminal check keeps the link off the pipes.
    let asked = free_port();
    let daemon = start_on(store.path(), asked);
    let port = daemon.port().expect(LISTENING);
    assert_eq!(port, asked, "the daemon listens on the asked port");
    let (status, _) = get(port, "/api/identity");
    assert_eq!(status, 200, "the daemon serves");
    let output = daemon.release();
    let code = stored_code(store.path());
    assert_eq!(code.len(), 32, "a setup code is written");
    assert!(
        !output.contains(&code),
        "the output holds the code: {output}"
    );
    assert!(
        !output.contains("#setup="),
        "the output holds a link: {output}"
    );
}
