//! The public API against the fake engine `engine_test_child`, through the
//! engine tunnel transport. No test here reaches a real engine.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

mod aliases;
mod calls;
#[cfg(target_os = "linux")]
mod cleanup;
mod counts;
mod detail;
mod list;
mod live;
mod log_lines;
mod logs;
mod objects;
mod operations;
mod origin;
mod removal;
mod restarts;
mod search;
mod shell;
mod tunnels;
mod windows_ports;
mod wsl;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ralphy_containers::{
    Engine, EngineCause, EngineError, Limits, Place, Transport, TunnelCommand,
};

/// How long a test waits for something that must happen.
const PATIENCE: Duration = Duration::from_secs(20);

/// `answer` with only the cause of its error.
fn cause_of<T>(answer: Result<T, EngineError>) -> Result<T, EngineCause> {
    answer.map_err(|error| error.cause().clone())
}

/// One fake engine and the log that all its tunnels share.
#[derive(Debug)]
struct Fake {
    temp: tempfile::TempDir,
    arguments: Vec<OsString>,
}

impl Fake {
    /// The engine whose answers are in `tests/fixtures/<name>`.
    fn new(name: &str, api: &str) -> Self {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        Self::serving(&fixtures.join(name), api)
    }

    fn serving(fixtures: &Path, api: &str) -> Self {
        let temp = tempfile::tempdir().expect("this test needs a temp dir");
        let log = temp.path().join("calls.log");
        let events = temp.path().join("events.log");
        let arguments = [
            "--fixtures".into(),
            fixtures.into(),
            "--log".into(),
            log.into(),
            "--events".into(),
            events.into(),
            "--api".into(),
            api.into(),
        ];
        Self {
            temp,
            arguments: arguments.into(),
        }
    }

    fn with(mut self, flag: &str, value: &str) -> Self {
        self.arguments.extend([flag.into(), value.into()]);
        self
    }

    async fn connect(&self, limits: &Limits) -> Result<Engine, EngineError> {
        Engine::connect(Transport::EngineTunnel(self.command()), *limits).await
    }

    fn command(&self) -> TunnelCommand {
        let program = PathBuf::from(env!("CARGO_BIN_EXE_engine_test_child"));
        TunnelCommand::new(program, self.arguments.clone())
    }

    /// This engine as an address of a search.
    fn place(&self) -> Place {
        Place::tunnel(self.command())
    }

    /// Sends `lines` on the event stream that is open.
    fn say(&self, lines: &[&str]) {
        let events = self.temp.path().join("events.log");
        let mut text = std::fs::read_to_string(&events).unwrap_or_default();
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        std::fs::write(events, text).expect("the event file is written");
    }

    /// Follows a file that [`Fake::print`] writes.
    fn with_logs(self) -> Self {
        let logs = self.temp.path().join("printed.log");
        let logs = logs.to_str().expect("a temp path is text").to_owned();
        self.with("--logs", &logs)
    }

    /// What the containers print now. The end of the last line goes in at once.
    fn print(&self, text: &[u8]) {
        let mut logs = std::fs::OpenOptions::new();
        let logs = logs.create(true).append(true);
        let opened = logs.open(self.temp.path().join("printed.log"));
        let written = opened.and_then(|mut file| std::io::Write::write_all(&mut file, text));
        written.expect("the file is written");
    }

    /// Every line of the log so far.
    fn log(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.temp.path().join("calls.log"));
        text.unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The requests of the log so far.
    fn requests(&self) -> Vec<String> {
        let mut lines = self.log();
        lines.retain(|line| line.contains(" /"));
        lines
    }

    fn count(&self, line: &str) -> usize {
        self.log().iter().filter(|found| *found == line).count()
    }

    /// Waits until `line` is in the log `times` times.
    async fn wait_for(&self, line: &str, times: usize) {
        let until = Instant::now() + PATIENCE;
        while self.count(line) < times {
            assert!(Instant::now() < until, "no `{line}` in {:?}", self.log());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}
