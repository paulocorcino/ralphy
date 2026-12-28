//! An engine that stops, moves or starts while a page shows the engines.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ralphy_containers::{Limits, Place, WatchTimes};
use serde_json::{json, Value};

use crate::live::{
    list_channel, next, only_events, serve_places, wait_until, watched, DOCKER, PATIENCE, QUIET,
};
use crate::page::Channel;
use crate::{later, Daemon, Fake};

/// Limits where the watch looks often and no tunnel is kept, so each call
/// starts the program again.
fn often() -> Limits {
    Limits {
        // Longer than a jump of the clock, which must not end a call.
        call: Duration::from_secs(600),
        idle_tunnels: 0,
        watch: WatchTimes {
            group: Duration::from_millis(50),
            load: Duration::from_millis(200),
            ..only_events()
        },
        ..Limits::default()
    }
}

/// A file whose text is the outage of a fake engine.
pub(crate) struct Outage(tempfile::TempDir);

impl Outage {
    pub(crate) fn new() -> Self {
        Self(tempfile::tempdir().expect("this test needs a temp dir"))
    }

    pub(crate) fn of(&self, engine: Fake) -> Fake {
        let file = self.0.path().join("outage");
        engine.with("--outage", file.to_str().expect("a temp path is text"))
    }

    pub(crate) fn is(&self, state: &str) {
        std::fs::write(self.0.path().join("outage"), state).expect("the file is written");
    }
}

/// A name of the fake program that can go away and come back.
struct Program {
    folder: tempfile::TempDir,
}

impl Program {
    fn new() -> Self {
        let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a temp dir");
        let program = Self { folder };
        let fake = env!("CARGO_BIN_EXE_daemon_engine_test_child");
        std::fs::hard_link(fake, program.path()).expect("a link");
        program
    }

    fn path(&self) -> PathBuf {
        let name = self.folder.path().join("tunnel");
        name.with_extension(std::env::consts::EXE_EXTENSION)
    }

    fn go(&self) {
        std::fs::rename(self.path(), self.folder.path().join("gone")).expect("the name goes");
    }

    fn come_back(&self) {
        std::fs::rename(self.folder.path().join("gone"), self.path()).expect("the name is back");
    }
}

fn engines(reply: &Value) -> Vec<Value> {
    let engines = reply.pointer("/daemons/0/engines");
    let engines = engines.and_then(Value::as_array);
    engines.expect("the reply has engines").clone()
}

/// The ID, the state and the version of each engine of a reply.
pub(crate) fn rows(reply: &Value) -> Vec<Value> {
    let row = |one: &Value| json!([one["id"], one["state"], one["version"]]);
    engines(reply).iter().map(row).collect()
}

/// Reads all frames that wait, so the next one is new.
async fn heard(channel: &mut Channel) {
    while next(channel, "containers.dirty", QUIET).await.is_some() {}
}

/// Moves the clock until the last search is old. The page answers the pings of
/// the daemon between the steps, or its socket would be closed.
async fn grow_old(channel: &mut Channel) {
    for _ in 0..2 {
        later(21).await;
        next(channel, "no such verb", QUIET).await;
    }
    later(21).await;
}

/// Loses the engine of `channel` for longer than a search is kept, and gets it
/// back.
async fn lose_and_return(
    (daemon, channel): (&Daemon, &mut Channel),
    lose: impl FnOnce(),
    come_back: impl FnOnce(),
) {
    let stopped = [json!([DOCKER, "stopped", "25.0.3"])];
    let ready = [json!([DOCKER, "ready", "25.0.3"])];
    assert_eq!(rows(&daemon.containers().await), ready);
    heard(channel).await;

    lose();
    let told = next(channel, "containers.dirty", PATIENCE).await;
    assert!(told.is_some(), "the page is told of the loss");
    assert_eq!(rows(&daemon.containers().await), stopped);
    grow_old(channel).await;
    let (_, searched) = daemon.get("/api/containers?local=1&fresh=1", None).await;
    assert_eq!(
        rows(&searched),
        stopped,
        "a new search does not take it away"
    );
    assert_eq!(rows(&daemon.containers().await), stopped);
    heard(channel).await;

    come_back();
    let told = next(channel, "containers.dirty", PATIENCE).await;
    assert!(told.is_some(), "the page is told of the return");
    assert_eq!(rows(&daemon.containers().await), ready, "the next read");
}

#[tokio::test]
async fn an_engine_that_comes_back_is_ready_after_an_old_search() {
    let outage = Outage::new();
    let engine = outage.of(Fake::new("docker", "1.44"));
    let (daemon, port) = serve_places([engine.place()], &often()).await;
    let mut channel = watched(&engine, port).await;
    let lose = || {
        outage.is("stopped");
        engine.say(&["end"]);
    };
    lose_and_return((&daemon, &mut channel), lose, || outage.is("")).await;
}

#[tokio::test]
async fn a_sole_engine_whose_address_goes_keeps_its_row() {
    let program = Program::new();
    let engine = Fake::new("docker", "1.44");
    let place = Place::tunnel(engine.run_by(&program.path()));
    let (daemon, port) = serve_places([place], &often()).await;
    let mut channel = watched(&engine, port).await;
    let lose = || {
        program.go();
        engine.say(&["end"]);
    };
    lose_and_return((&daemon, &mut channel), lose, || program.come_back()).await;
}

#[tokio::test]
async fn a_lost_engine_is_not_asked_by_a_read() {
    let outage = Outage::new();
    let silent = outage.of(Fake::new("docker", "1.44"));
    let podman = Fake::new("podman", "1.40");
    let limits = Limits {
        call: Duration::from_secs(3),
        watch: WatchTimes {
            ping: Duration::from_millis(100),
            ..only_events()
        },
        ..Limits::default()
    };
    let (daemon, port) = serve_places([silent.place(), podman.place()], &limits).await;
    let mut channel = list_channel(port).await;
    wait_until("both are watched", || {
        silent.count("streaming") + podman.count("streaming") == 2
    })
    .await;
    daemon.containers().await;
    heard(&mut channel).await;
    let asked = || [&silent, &podman].map(|one| one.asked("/containers/json"));
    let before = asked();
    daemon.containers().await;
    let after = asked();
    assert_eq!(after, before.map(|n| n + 1), "a read asks each engine");

    outage.is("silent");
    let told = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert_eq!(
        told.expect("the page is told of the loss")["engine"],
        DOCKER
    );
    let reply = daemon.containers().await;
    assert_eq!(asked(), [after[0], after[1] + 1], "only the other is asked");
    let states: Vec<_> = engines(&reply)
        .iter()
        .map(|one| json!([one["kind"], one["state"], one["reason"]]))
        .collect();
    let wanted = [
        json!(["wsl-containers", "not-reachable", "timed-out"]),
        json!(["podman", "ready", null]),
    ];
    assert_eq!(states, wanted);
}

#[tokio::test]
async fn a_watched_engine_that_fails_makes_no_early_search() {
    let outage = Outage::new();
    let engine = outage.of(Fake::new("docker", "1.44"));
    let (daemon, port) = serve_places([engine.place()], &often()).await;
    let mut channel = watched(&engine, port).await;
    heard(&mut channel).await;
    outage.is("busy");
    engine.say(&["end"]);
    let told = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert!(told.is_some(), "the page is told of the loss");
    daemon.get("/api/containers?local=1&fresh=1", None).await;
    let searches = engine.asked("/version");
    later(6).await;
    // The watch looks at the age of the search every 200 ms.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(engine.asked("/version"), searches);
}

#[tokio::test]
async fn an_engine_that_fails_in_other_words_is_no_news() {
    let outage = Outage::new();
    let engine = outage.of(Fake::new("docker", "1.44"));
    let (daemon, port) = serve_places([engine.place()], &often()).await;
    let mut channel = watched(&engine, port).await;
    heard(&mut channel).await;
    outage.is("busy");
    engine.say(&["end"]);
    let told = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert!(told.is_some(), "the page is told of the loss");
    let words = async || engines(&daemon.containers().await)[0]["engine_text"].clone();
    let before = words().await;
    let tries = engine.asked("/_ping");
    let more = next(&mut channel, "containers.dirty", QUIET).await;
    assert_eq!(more, None, "it is the same failure");
    assert!(engine.asked("/_ping") > tries, "it failed again");
    assert_ne!(words().await, before, "in other words");
}

#[tokio::test]
async fn an_engine_that_starts_is_shown_with_no_refresh() {
    let program = Program::new();
    let engine = Fake::new("docker", "1.44");
    let place = Place::tunnel(engine.run_by(&program.path()));
    program.go();
    let (daemon, port) = serve_places([place], &often()).await;
    let mut channel = list_channel(port).await;
    assert_eq!(rows(&daemon.containers().await), Vec::<Value>::new());

    program.come_back();
    let none = next(&mut channel, "containers.dirty", QUIET).await;
    assert_eq!(none, None, "the search is not old yet");
    grow_old(&mut channel).await;
    let told = next(&mut channel, "containers.dirty", PATIENCE).await;
    assert_eq!(told.expect("the page is told")["engine"], DOCKER);
    let ready = [json!([DOCKER, "ready", "25.0.3"])];
    assert_eq!(rows(&daemon.containers().await), ready);
}

#[tokio::test]
async fn an_engine_at_another_address_is_one_engine() {
    let outage = Outage::new();
    let program = Program::new();
    let first = outage.of(Fake::new("docker", "1.44"));
    let second = Fake::new("docker", "1.44");
    let other = Place::tunnel(second.run_by(&program.path()));
    program.go();
    let (daemon, port) = serve_places([first.place(), other], &often()).await;
    let mut channel = watched(&first, port).await;

    outage.is("stopped");
    first.say(&["end"]);
    program.come_back();
    heard(&mut channel).await;
    grow_old(&mut channel).await;
    wait_until("the other address is watched", || {
        second.count("streaming") == 1
    })
    .await;
    let reply = daemon.containers().await;
    let states: Vec<_> = engines(&reply)
        .iter()
        .map(|one| json!([one["id"], one["state"]]))
        .collect();
    // The first address still says that nothing runs there.
    assert_eq!(states, [json!([null, "stopped"]), json!([DOCKER, "ready"])]);
}

#[tokio::test]
async fn another_engine_at_the_same_address_takes_the_row() {
    const OTHER: &str = "99999999-2222-4333-8444-555555555555";
    let folder = tempfile::tempdir().expect("this test needs a temp dir");
    let engine = Fake::new("docker", "1.44");
    let fixtures = PathBuf::from(engine.arguments.get(1).expect("the folder of the fake"));
    for name in ["version.json", "info.json", "containers_json.json"] {
        std::fs::copy(fixtures.join(name), folder.path().join(name)).expect("a copy");
    }
    // The last flag wins.
    let copies = folder.path().to_str().expect("a temp path is text");
    let engine = engine.with("--fixtures", copies);
    let (daemon, port) = serve_places([engine.place()], &often()).await;
    let mut channel = watched(&engine, port).await;

    let info = folder.path().join("info.json");
    let text = std::fs::read_to_string(&info).expect("the fixture reads");
    std::fs::write(&info, text.replace(DOCKER, OTHER)).expect("the file is written");
    grow_old(&mut channel).await;
    wait_until("the other engine is watched", || {
        engine.count("streaming") == 2
    })
    .await;
    let ready = [json!([OTHER, "ready", "25.0.3"])];
    assert_eq!(rows(&daemon.containers().await), ready);
}

/// What the daemon logs.
#[derive(Clone, Default)]
pub(crate) struct Lines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let mut lines = self.0.lock().expect("no test panics with the lock");
        lines.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

thread_local! {
    /// Held as long as the thread, whose capture ends with it.
    static LOG_OF_THREAD: Cell<Option<tracing::subscriber::DefaultGuard>> =
        const { Cell::new(None) };
}

impl Lines {
    /// Everything that this thread logs from now on, down to `level`.
    pub(crate) fn of(level: tracing::Level) -> (Self, tracing::subscriber::DefaultGuard) {
        let lines = Self::default();
        let writer = lines.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(level)
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        (lines, tracing::subscriber::set_default(subscriber))
    }

    /// Runs `test` with everything that is logged, also on the threads for blocking work.
    pub(crate) fn of_every_thread(level: tracing::Level, test: impl AsyncFnOnce(Self)) {
        let (lines, _log) = Self::of(level);
        let log = tracing::dispatcher::get_default(Clone::clone);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .on_thread_start(move || {
                LOG_OF_THREAD.set(Some(tracing::dispatcher::set_default(&log)));
            })
            .build();
        runtime.expect("a runtime starts").block_on(test(lines));
    }

    pub(crate) fn text(&self) -> String {
        let bytes = self.0.lock().expect("no test panics with the lock");
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The level of each line that holds `text`.
    fn levels(&self, text: &str) -> Vec<String> {
        let lines = self.text();
        let with = lines.lines().filter(|line| line.contains(text));
        with.filter_map(|line| line.split_whitespace().next().map(str::to_owned))
            .collect()
    }
}

#[tokio::test]
async fn the_log_tells_the_life_of_a_watch_at_debug_level() {
    let (lines, _log) = Lines::of(tracing::Level::DEBUG);
    let engine = Fake::new("docker", "1.44");
    let (daemon, port) = serve_places([engine.place()], &often()).await;
    let mut channel = watched(&engine, port).await;
    daemon.containers().await;
    engine.say(&["end"]);
    wait_until("the stream is opened again", || {
        engine.count("streaming") == 2
    })
    .await;
    grow_old(&mut channel).await;
    let searches = || lines.levels("looked for a container engine");
    wait_until("the watch searches again", || searches().len() > 1).await;
    channel.close_channel().await.expect("the socket is open");
    let ends = || lines.levels("stopped watching a container engine");
    wait_until("the watch ends", || !ends().is_empty()).await;

    assert_eq!(searches(), ["INFO", "DEBUG"]);
    assert_eq!(
        lines.levels("started watching a container engine"),
        ["DEBUG"]
    );
    let mut again = lines.levels("reconnecting to a container engine");
    again.dedup();
    assert_eq!(again, ["DEBUG"]);
    assert_eq!(ends(), ["DEBUG"]);
    let text = lines.text();
    for value in ["forbidden", "shop-db-1", "postgres"] {
        assert!(!text.contains(value), "{value} in {text}");
    }
}
