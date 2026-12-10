//! `ralphy vault` against a daemon of its own: a temp store, a free port, and a temp checkout
//! whose vault the test creates as the operator. The CLI then runs in a folder of the checkout,
//! with the store and so with the daemon's token.

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;

const SLUG: &str = "owner/vault-cli";

/// A daemon on a free port with its own store, and a checkout with an open vault.
struct Scene {
    store: TempDir,
    checkout: TempDir,
    daemon: Child,
    port: u16,
}

impl Scene {
    fn with_vault(password: &str) -> Scene {
        let store = tempfile::tempdir().expect("a temp store");
        let checkout = tempfile::tempdir().expect("a temp checkout");
        std::fs::create_dir(checkout.path().join("src")).expect("a folder of the checkout");
        std::fs::write(store.path().join("daemon-release-watch-off"), "").expect("the marker");
        let mut repos = ralphy_daemon::registry::RegistryStore::default();
        repos.upsert(SLUG, &checkout.path().to_string_lossy());
        ralphy_daemon::registry::save_to(&repos, &store.path().join("repos.toml"))
            .expect("the registry");
        let (daemon, port) = start_daemon(store.path());
        let scene = Scene {
            store,
            checkout,
            daemon,
            port,
        };
        let payload = json!({ "repo": SLUG, "password": password, "confirm": password });
        assert_ok(&scene.operator("vault.create", &payload));
        scene
    }

    /// `POST /api/command` as the operator: from this computer, with no token.
    fn operator(&self, verb: &str, payload: &Value) -> Value {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        let url = format!("http://127.0.0.1:{}/api/command", self.port);
        let body = json!({ "id": 1, "verb": verb, "payload": payload });
        let mut resp = agent
            .post(&url)
            .send_json(&body)
            .expect("the daemon answers");
        resp.body_mut().read_json().expect("the reply is JSON")
    }

    /// The secret `api`: a text field `user` named `API_USER`, and the hidden field `value`.
    fn save_api(&self, hidden: &str) {
        let fields = json!([
            { "name": "user", "kind": "text", "env": "API_USER", "value": "ana" },
            { "name": "value", "kind": "hidden", "value": hidden },
        ]);
        let payload = json!({ "repo": SLUG, "secret": "api", "fields": fields });
        assert_ok(&self.operator("vault.secret.save", &payload));
    }

    /// `ralphy vault <args>` in a folder of the checkout, with stdin closed.
    fn vault(&self, args: &[&str]) -> Output {
        self.vault_in(&self.checkout.path().join("src"), args)
    }

    fn vault_in(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args)
            .stdin(Stdio::null())
            .output()
            .expect("spawning ralphy")
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut cmd = crate::support::ralphy_command();
        cmd.arg("vault")
            .args(args)
            .current_dir(cwd)
            .env("RALPHY_DAEMON_DIR", self.store.path())
            .env_remove("RALPHY_DAEMON_TOKEN");
        cmd
    }

    fn stop(daemon: &mut Child) {
        let stopped = daemon.kill().and_then(|()| daemon.wait());
        let panicking = std::thread::panicking();
        assert!(
            stopped.is_ok() || panicking,
            "stopping the test daemon: {stopped:?}"
        );
    }

    /// Closes the vault on this computer: the key store forgets its identity.
    fn close(&self) {
        let vaults = std::fs::read_dir(self.store.path().join("vaults")).expect("the key store");
        for file in vaults.map(|e| e.expect("a key store file").path()) {
            if file.extension().is_some_and(|ext| ext == "identity") {
                std::fs::remove_file(file).expect("the identity is removed");
            }
        }
    }

    /// Every file of the store the daemon writes text to: its log, its audit, the record of uses.
    fn written_by_the_daemon(&self) -> String {
        let mut files = vec![
            self.store.path().join("daemon-stderr.log"),
            self.store.path().join("daemon-audit.jsonl"),
        ];
        let vaults = std::fs::read_dir(self.store.path().join("vaults")).expect("the key store");
        let uses = vaults.map(|e| e.expect("a key store file").path());
        files.extend(uses.filter(|p| p.to_string_lossy().ends_with(".uses.jsonl")));
        let texts = files
            .iter()
            .map(|f| std::fs::read_to_string(f).unwrap_or_default());
        texts.collect::<Vec<_>>().join("\n")
    }

    fn uses(&self) -> String {
        let vaults = std::fs::read_dir(self.store.path().join("vaults")).expect("the key store");
        let mut uses = vaults.map(|e| e.expect("a key store file").path());
        let file = uses.find(|p| p.to_string_lossy().ends_with(".uses.jsonl"));
        std::fs::read_to_string(file.expect("a record of uses")).expect("the record reads")
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        Scene::stop(&mut self.daemon);
    }
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    listener.local_addr().expect("the port").port()
}

/// `ralphy daemon` on a free port, with its log in the store; returns once it answers.
fn start_daemon(store: &Path) -> (Child, u16) {
    let port = free_port();
    let mut daemon = spawn_daemon(store, port);
    let ready = wait_until_ready(store, port, &mut daemon);
    if ready.is_err() {
        Scene::stop(&mut daemon);
    }
    let log = std::fs::read_to_string(store.join("daemon-stderr.log")).unwrap_or_default();
    assert_eq!(ready, Ok(()), "the test daemon log: {log}");
    (daemon, port)
}

fn spawn_daemon(store: &Path, port: u16) -> Child {
    let log = std::fs::File::create(store.join("daemon-stderr.log")).expect("the log file");
    crate::support::ralphy_command()
        .args(["daemon", "--port", &port.to_string()])
        .env("RALPHY_DAEMON_DIR", store)
        .env("RALPHY_USAGE_DIR", store.join("usage"))
        .env("RALPHY_EVENTS_DIR", store.join("events"))
        .env("RUST_LOG", "debug")
        .env_remove("RALPHY_DAEMON_TOKEN")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("spawning the daemon")
}

/// Waits until the daemon has written its pid file and its port answers.
fn wait_until_ready(store: &Path, port: u16, daemon: &mut Child) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        let pidfile = store.join("daemon.pid").is_file();
        if pidfile && std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Ok(());
        }
        if let Ok(Some(status)) = daemon.try_wait() {
            return Err(format!("the test daemon ended with {status}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("the test daemon did not answer on port {port}"))
}

fn child() -> &'static str {
    env!("CARGO_BIN_EXE_vault_env_test_child")
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn run_masks_every_hidden_value_in_the_child_output() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-run-c21";
    let scene = Scene::with_vault("correct-horse-vault-cli-run-c21");
    scene.save_api(HIDDEN);
    let out = scene.vault(&["run", "--secret", "api", "--", child(), "env"]);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    for stream in [&stdout, &stderr] {
        assert!(stream.contains("API_VALUE=***"), "{stream}");
        assert!(
            stream.contains("API_USER=ana"),
            "a text value is not masked: {stream}"
        );
        assert!(!stream.contains(HIDDEN), "{stream}");
    }
}

#[test]
fn a_value_split_across_two_reads_is_masked() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-split-c22";
    let scene = Scene::with_vault("correct-horse-vault-cli-split-c22");
    scene.save_api(HIDDEN);
    let out = scene.vault(&[
        "run",
        "--secret",
        "api",
        "--",
        child(),
        "split",
        "API_VALUE",
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert_eq!(stdout.trim_end(), "***", "{stdout}");
}

#[test]
fn run_with_no_secret_is_refused() {
    let folder = tempfile::tempdir().expect("a temp folder");
    let marker = folder.path().join("ran");
    let marker_arg = marker.to_string_lossy().into_owned();
    let out = crate::support::ralphy_command()
        .args(["vault", "run", "--", child(), "touch", &marker_arg])
        .current_dir(folder.path())
        .env("RALPHY_DAEMON_DIR", folder.path())
        .stdin(Stdio::null())
        .output()
        .expect("spawning ralphy");
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("--secret"),
        "the refusal names --secret: {stderr}"
    );
    assert!(!marker.exists(), "the command ran");
}

#[test]
fn run_returns_the_exit_code_of_the_command() {
    let scene = Scene::with_vault("correct-horse-vault-cli-exit-c24");
    scene.save_api("correct-horse-vault-hidden-cli-exit-c24");
    let out = scene.vault(&["run", "--secret", "api", "--", child(), "exit", "7"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", text(&out.stderr));
}

#[test]
fn run_ends_when_the_command_ends_while_its_child_holds_the_output() {
    let scene = Scene::with_vault("correct-horse-vault-cli-held-c25");
    scene.save_api("correct-horse-vault-hidden-cli-held-c25");
    let folder = tempfile::tempdir().expect("a temp folder");
    let (release, stdout) = (folder.path().join("release"), folder.path().join("stdout"));
    let release_arg = release.to_string_lossy().into_owned();
    let args = [
        "run",
        "--secret",
        "api",
        "--",
        child(),
        "grandchild",
        &release_arg,
    ];
    let started = Instant::now();
    let status = scene
        .command(&scene.checkout.path().join("src"), &args)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&stdout).expect("the output file"))
        .stderr(Stdio::null())
        .status()
        .expect("running ralphy");
    let took = started.elapsed();
    std::fs::write(&release, "").expect("the held process is released");
    assert!(status.success(), "{status}");
    assert!(took < Duration::from_secs(30), "run waited {took:?}");
    let out = std::fs::read_to_string(&stdout).expect("the output reads");
    assert_eq!(out.trim_end(), "the command is done");
}

/// The value of the field `field` of `api` as `vault show api` prints it.
fn shown_value(scene: &Scene, field: &str) -> String {
    let out = scene.vault(&["show", "api"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let line = stdout
        .lines()
        .find(|l| l.split_whitespace().next() == Some(field));
    assert!(line.is_some(), "no line for {field}: {stdout}");
    let last = line.and_then(|l| l.split_whitespace().last());
    last.unwrap_or_default().to_owned()
}

#[test]
fn set_reads_the_value_from_stdin_and_refuses_it_as_an_argument() {
    const AS_ARGUMENT: &str = "correct-horse-vault-text-cli-set-c25-argument";
    let scene = Scene::with_vault("correct-horse-vault-cli-set-c25");
    scene.save_api("correct-horse-vault-hidden-cli-set-c25");

    let mut set = scene.command(&scene.checkout.path().join("src"), &["set", "api", "user"]);
    let mut running = set
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawning ralphy");
    let mut stdin = running.stdin.take().expect("the stdin of ralphy");
    std::io::Write::write_all(&mut stdin, b"bea\n").expect("writing the value");
    drop(stdin);
    let out = running.wait_with_output().expect("ralphy ends");
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert_eq!(shown_value(&scene, "user"), "bea");

    let out = scene.vault(&["set", "api", "user", AS_ARGUMENT]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("stdin"),
        "the refusal says where the value goes: {stderr}"
    );
    assert!(!stderr.contains(AS_ARGUMENT), "{stderr}");
    assert_eq!(
        shown_value(&scene, "user"),
        "bea",
        "the argument was stored"
    );
}

/// `ralphy vault set api <field> [flags]` with `value` on stdin.
fn set_field(scene: &Scene, args: &[&str], value: &str) {
    let args = [&["set", "api"], args].concat();
    let mut running = scene
        .command(&scene.checkout.path().join("src"), &args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawning ralphy");
    let mut stdin = running.stdin.take().expect("the stdin of ralphy");
    std::io::Write::write_all(&mut stdin, value.as_bytes()).expect("writing the value");
    drop(stdin);
    let out = running.wait_with_output().expect("ralphy ends");
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
}

#[test]
fn a_new_field_set_without_a_flag_is_hidden_and_text_asks_for_text() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-set-c29";
    let scene = Scene::with_vault("correct-horse-vault-cli-set-c29");
    scene.save_api("correct-horse-vault-hidden-cli-set-c29-old");
    set_field(&scene, &["token"], HIDDEN);
    set_field(&scene, &["region", "--text"], "eu-west");
    assert_eq!(shown_value(&scene, "token"), "(hidden)");
    assert_eq!(shown_value(&scene, "region"), "eu-west");
    let out = scene.vault(&["run", "--secret", "api", "--", child(), "env"]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert!(stdout.contains("API_TOKEN=***"), "{stdout}");
    assert!(stdout.contains("API_REGION=eu-west"), "{stdout}");
    assert!(!stdout.contains(HIDDEN), "{stdout}");
}

#[test]
fn every_command_fails_without_a_prompt_when_the_vault_is_closed() {
    let scene = Scene::with_vault("correct-horse-vault-cli-closed-c26");
    scene.save_api("correct-horse-vault-hidden-cli-closed-c26");
    std::fs::write(scene.checkout.path().join("app.env"), "A=1").expect("the file");
    scene.close();
    let commands: [&[&str]; 5] = [
        &["list"],
        &["show", "api"],
        &["run", "--secret", "api", "--", child(), "env"],
        &["set", "api", "user"],
        &["add", "app.env"],
    ];
    for args in commands {
        let started = Instant::now();
        let out = scene.vault(args);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{args:?}: {stderr}");
        assert!(
            stderr.contains("Open the vault in the workbench first."),
            "{args:?}: {stderr}"
        );
        assert!(
            !text(&out.stdout).contains("API_USER"),
            "{args:?} ran the command"
        );
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{args:?} waited"
        );
    }
}

#[test]
fn a_command_outside_a_checkout_does_not_reach_the_vault() {
    let scene = Scene::with_vault("correct-horse-vault-cli-outside-c27");
    scene.save_api("correct-horse-vault-hidden-cli-outside-c27");
    let elsewhere = tempfile::tempdir().expect("a folder outside the project");
    let out = scene.vault_in(elsewhere.path(), &["list"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("not in a project the daemon knows"),
        "{stderr}"
    );
    assert!(!text(&out.stdout).contains("api"), "the list was printed");
    assert!(
        scene.vault(&["list"]).status.success(),
        "the checkout's own list fails"
    );
}

#[test]
fn the_hidden_value_is_in_no_log_line_or_record_of_use() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-logs-c28";
    let scene = Scene::with_vault("correct-horse-vault-cli-logs-c28");
    scene.save_api(HIDDEN);
    let out = scene.vault(&["run", "--secret", "api", "--", child(), "env"]);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let uses = scene.uses();
    assert!(uses.contains("\"run\""), "the run is recorded: {uses}");
    let written = scene.written_by_the_daemon();
    assert!(
        written.contains("vault.env"),
        "the daemon log has the call: {written}"
    );
    assert!(!written.contains(HIDDEN), "{written}");
}
