//! `GET /api/containers` and its switch, against the fake engine
//! `daemon_engine_test_child`. No test here reaches a real engine.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

mod access;
mod detail;
mod ending;
mod live;
mod logs;
mod lost;
mod objects;
mod operations;
mod origin;
mod peer_reads;
mod peers;
mod read;
mod relayed;
mod reveal;
mod said;
mod shell;
mod wsl;

#[path = "../support/golden.rs"]
mod golden;
#[path = "../support/page.rs"]
pub mod page;

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt as _;
use ralphy_containers::{EngineKind, EngineSearch, Limits, Place, Programs, TunnelCommand};
use ralphy_daemon::auth::AuthState;
use ralphy_daemon::identity::Identity;
use ralphy_daemon::{router_with_engines, StorePaths};
use serde_json::{json, Value};
use tower::ServiceExt as _;

/// Moves only the clock of the daemon: an engine is a real process.
async fn later(seconds: u64) {
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(seconds)).await;
    tokio::time::resume();
}

const DAEMON_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// One fake engine, and the log of what was asked of it.
struct Fake {
    log: tempfile::TempDir,
    arguments: Vec<OsString>,
}

impl Fake {
    /// The engine whose answers are in the fixtures `name` of `ralphy-containers`.
    fn new(name: &str, api: &str) -> Self {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let fixtures = crates.join("ralphy-containers/tests/fixtures").join(name);
        let log = tempfile::tempdir().expect("this test needs a temp dir");
        let arguments = vec![
            "--fixtures".into(),
            fixtures.into(),
            "--log".into(),
            log.path().join("calls.log").into(),
            "--events".into(),
            log.path().join("events.log").into(),
            "--api".into(),
            api.into(),
        ];
        Self { log, arguments }
    }

    fn with(mut self, flag: &str, value: &str) -> Self {
        self.arguments.extend([flag.into(), value.into()]);
        self
    }

    fn place(&self) -> Place {
        Place::tunnel(self.command())
    }

    fn command(&self) -> TunnelCommand {
        self.run_by(Path::new(env!("CARGO_BIN_EXE_daemon_engine_test_child")))
    }

    /// The same engine behind another name of the fake.
    fn run_by(&self, program: &Path) -> TunnelCommand {
        TunnelCommand::new(program, self.arguments.clone())
    }

    /// Follows a file that [`Fake::print`] writes.
    fn with_logs(self) -> Self {
        let logs = self.log.path().join("printed.log");
        let logs = logs.to_str().expect("a temp path is text").to_owned();
        self.with("--logs", &logs)
    }

    /// What the containers print now, in the lines of the fake.
    fn print(&self, text: &str) {
        let mut logs = std::fs::OpenOptions::new();
        let logs = logs.create(true).append(true);
        let opened = logs.open(self.log.path().join("printed.log"));
        let written = opened.and_then(|mut file| file.write_all(text.as_bytes()));
        written.expect("the file is written");
    }

    /// Everything the engine saw, a new connection included.
    fn log(&self) -> String {
        std::fs::read_to_string(self.log.path().join("calls.log")).unwrap_or_default()
    }

    /// Sends `lines` on the event streams that are open.
    fn say(&self, lines: &[&str]) {
        let events = self.log.path().join("events.log");
        let mut text = std::fs::read_to_string(&events).unwrap_or_default();
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        std::fs::write(events, text).expect("the event file is written");
    }

    /// How often `line` is in the log.
    fn count(&self, line: &str) -> usize {
        self.log().lines().filter(|found| *found == line).count()
    }

    /// How many requests of `path` the engine got.
    fn asked(&self, path: &str) -> usize {
        let log = self.log();
        let targets = log.lines().filter_map(|line| line.split(' ').nth(1));
        targets.filter(|target| target.contains(path)).count()
    }
}

/// A daemon over a store of its own that looks for engines at `places` only.
struct Daemon {
    router: axum::Router,
    store: tempfile::TempDir,
    stop: tokio::sync::watch::Sender<bool>,
}

impl Daemon {
    fn new(places: impl IntoIterator<Item = Place>, auth: Arc<AuthState>) -> Self {
        Self::with_limits(places, auth, &Limits::default())
    }

    fn with_limits(
        places: impl IntoIterator<Item = Place>,
        auth: Arc<AuthState>,
        limits: &Limits,
    ) -> Self {
        Self::searching(EngineSearch::of(places, Self::patient(limits)), auth)
    }

    /// A daemon whose only engine is `engine`, which is also the `wslc` of the machine:
    /// what a tunnel reaches is WSL containers, and those start by their program.
    fn of(engine: &Fake, auth: Arc<AuthState>) -> Self {
        let search = EngineSearch::of([engine.place()], Self::patient(&Limits::default()));
        let programs = Programs::default().with(EngineKind::WslContainers, engine.command());
        Self::searching(search.with_programs(programs), auth)
    }

    /// Longer than the fake takes to start on a busy machine.
    fn patient(limits: &Limits) -> Limits {
        Limits {
            search: Duration::from_secs(30),
            tunnel_health: Duration::from_secs(30),
            counts_after: Duration::from_secs(30),
            ..*limits
        }
    }

    fn searching(search: EngineSearch, auth: Arc<AuthState>) -> Self {
        let store = tempfile::tempdir().expect("this test needs a temp dir");
        Self::over(store, search, auth)
    }

    /// A daemon that starts on a store with files of an earlier one.
    fn over(store: tempfile::TempDir, search: EngineSearch, auth: Arc<AuthState>) -> Self {
        Self::named(DAEMON_ID, store, search, auth)
    }

    fn named(
        id: &str,
        store: tempfile::TempDir,
        search: EngineSearch,
        auth: Arc<AuthState>,
    ) -> Self {
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let identity = Identity {
            id: id.parse().expect("the test id parses"),
            name: "anvil".to_owned(),
            avatar: "🐙".to_owned(),
        };
        let router = router_with_engines(
            Some(identity),
            store.path().join("repos.toml"),
            (PathBuf::from("does-not-exist"), StorePaths::default()),
            (Instant::now(), stopped),
            (auth, search),
        );
        Self {
            router,
            store,
            stop,
        }
    }

    async fn get(&self, path: &str, bearer: Option<&str>) -> (StatusCode, Value) {
        let mut request = Request::get(path).header(header::HOST, "127.0.0.1");
        if let Some(token) = bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        self.send(request.body(Body::empty())).await
    }

    /// The reply of the route to the page.
    async fn containers(&self) -> Value {
        let (status, reply) = self.get("/api/containers", None).await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        reply
    }

    /// Turns the view on or off, as the settings of the page do.
    async fn switch(&self, on: bool) {
        let turn = self.command("containers.enable", json!({ "enabled": on }), None);
        let (status, reply) = turn.await;
        assert_eq!(status, StatusCode::OK, "{reply}");
        let file = std::fs::read_to_string(self.store.path().join("daemon.toml"));
        let file = file.expect("the switch writes the setting");
        assert!(file.contains(&format!("containers = {on}")), "{file}");
    }

    async fn command(
        &self,
        verb: &str,
        payload: Value,
        bearer: Option<&str>,
    ) -> (StatusCode, Value) {
        self.post("/api/command", verb, payload, bearer).await
    }

    /// Sends a verb to `path`, as the page or another daemon does.
    async fn post(
        &self,
        path: &str,
        verb: &str,
        payload: Value,
        bearer: Option<&str>,
    ) -> (StatusCode, Value) {
        let command = json!({ "id": 1, "verb": verb, "payload": payload });
        let mut request = Request::post(path)
            .header(header::HOST, "127.0.0.1")
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        self.send(request.body(Body::from(command.to_string())))
            .await
    }

    /// The status and the body, as JSON or as text.
    async fn send(&self, request: axum::http::Result<Request<Body>>) -> (StatusCode, Value) {
        let request = request.expect("the request is well formed");
        let reply = self.router.clone().oneshot(request).await;
        let reply = reply.expect("the router answers");
        let status = reply.status();
        let body = reply.into_body().collect().await;
        let body = body.expect("the body reads").to_bytes();
        let text = || Value::String(String::from_utf8_lossy(&body).into_owned());
        (
            status,
            serde_json::from_slice(&body).unwrap_or_else(|_| text()),
        )
    }
}
