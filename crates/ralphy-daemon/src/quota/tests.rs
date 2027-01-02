//! The quota state with a given clock and a fake `Spawner` that plays
//! `ralphy quota read`.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use jiff::{SignedDuration, Timestamp};

use super::fold::{fold, Reading};
use super::reading::{CliFailure, Limit, Window};
use super::runner::{Outcome, Runner, Why, RUN_FOLDER};
use super::schedule::{due, Facts, Failures, Interest};
use super::{live_agents, QuotaState, TICK};
use crate::dispatch::{Child, Spawner};
use crate::session::Agent;

/// The line of the shared reply `quota.read`, as the CLI prints it.
const OK_LINE: &str = concat!(
    r#"{"status":"ok","agent":"codex","limits":["#,
    r#"{"group":null,"window":"weekly","minutes":10080,"used_percent":40.0,"#,
    r#""resets_at":"2030-12-17T10:00:00Z"},"#,
    r#"{"group":null,"window":"five_hour","minutes":300,"used_percent":12.0,"#,
    r#""resets_at":"2026-12-11T14:00:00Z"}]}"#
);
const FAILED_LINE: &str = r#"{"status":"failed","agent":"codex","reason":"timed_out"}"#;
const MARKER: &str = "quota-secret-marker";

pub(super) fn at(text: &str) -> Timestamp {
    text.parse().expect("a fixed time")
}

pub(super) fn mins(n: i64) -> SignedDuration {
    SignedDuration::from_mins(n)
}

pub(super) fn later(t: Timestamp, by: SignedDuration) -> Timestamp {
    t.checked_add(by).expect("a time in range")
}

pub(super) const NOW: &str = "2026-12-11T12:00:00Z";

/// What the fake `ralphy` answers to one spawn.
pub(super) struct Reply {
    code: i32,
    stdout: String,
    stderr: String,
}

pub(super) fn ok(stdout: &str) -> Reply {
    Reply {
        code: 0,
        stdout: format!("{stdout}\n"),
        stderr: String::new(),
    }
}

/// One spawn: the argv, the cwd, and the names in the cwd at that moment.
type Spawn = (String, PathBuf, Vec<OsString>);

#[derive(Default)]
pub(super) struct Fake {
    replies: Mutex<VecDeque<Reply>>,
    spawned: Mutex<Vec<Spawn>>,
    /// When set, a spawn waits until it is `true`.
    gate: Option<Arc<(Mutex<bool>, Condvar)>>,
}

impl Fake {
    pub(super) fn answering(replies: Vec<Reply>) -> Arc<Fake> {
        Arc::new(Fake {
            replies: Mutex::new(replies.into()),
            ..Fake::default()
        })
    }

    pub(super) fn spawned(&self) -> Vec<Spawn> {
        self.spawned
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct FakeChild(Reply);

impl Child for FakeChild {
    fn pid(&self) -> Option<u32> {
        None
    }
    fn wait(&mut self) -> anyhow::Result<Option<i32>> {
        Ok(Some(self.0.code))
    }
    fn take_output(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        let bytes = std::mem::take(&mut self.0.stdout).into_bytes();
        Some(Box::new(Cursor::new(bytes)))
    }
    fn take_stderr(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        let bytes = std::mem::take(&mut self.0.stderr).into_bytes();
        Some(Box::new(Cursor::new(bytes)))
    }
}

impl Spawner for Arc<Fake> {
    fn spawn(
        &self,
        _program: &OsStr,
        args: &[&str],
        cwd: &Path,
        _daemon_id: Option<&str>,
    ) -> anyhow::Result<Box<dyn Child>> {
        let names = std::fs::read_dir(cwd)?
            .map(|entry| entry.map(|e| e.file_name()))
            .collect::<Result<Vec<_>, _>>()?;
        let spawn = (args.join(" "), cwd.to_path_buf(), names);
        self.spawned
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(spawn);
        if let Some(gate) = &self.gate {
            let (open, opened) = &**gate;
            let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
            while !*open {
                open = opened.wait(open).unwrap_or_else(PoisonError::into_inner);
            }
        }
        let reply = self
            .replies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        Ok(Box::new(FakeChild(reply.unwrap_or_else(|| ok("")))))
    }
}

pub(super) fn runner(fake: &Arc<Fake>, store: &Path) -> Arc<Runner> {
    Arc::new(Runner {
        spawner: Arc::new(Arc::clone(fake)),
        exe: OsString::from("ralphy"),
        store: store.to_path_buf(),
    })
}

fn limit(group: Option<&str>, window: Window, used: f64, resets_at: Option<&str>) -> Limit {
    Limit {
        group: group.map(str::to_owned),
        window,
        minutes: None,
        used_percent: used,
        resets_at: resets_at.map(at),
    }
}

fn facts(interest: Interest, age: Option<i64>, in_flight: bool) -> Facts {
    Facts {
        interest,
        last_reading: age.map(|m| at(NOW).checked_sub(mins(m)).expect("a time in range")),
        failures: Failures::default(),
        in_flight,
    }
}

#[test]
fn the_quota_schedule_reads_only_when_due() {
    use Interest::{Continued, None as NoInterest, Returned};
    let rows: &[(&str, Facts, bool)] = &[
        (
            "no interest, no reading",
            facts(NoInterest, None, false),
            false,
        ),
        (
            "no interest, an old reading",
            facts(NoInterest, Some(60), false),
            false,
        ),
        (
            "interest, no reading yet",
            facts(Continued, None, false),
            true,
        ),
        (
            "interest, a reading of 14 minutes",
            facts(Continued, Some(14), false),
            false,
        ),
        (
            "interest, a reading of 15 minutes",
            facts(Continued, Some(15), false),
            true,
        ),
        (
            "interest returns past 5 minutes",
            facts(Returned, Some(6), false),
            true,
        ),
        (
            "interest returns at 5 minutes",
            facts(Returned, Some(5), false),
            false,
        ),
        (
            "interest returns under 5 minutes",
            facts(Returned, Some(3), false),
            false,
        ),
        ("a read in flight", facts(Continued, Some(30), true), false),
        (
            "a read in flight as interest returns",
            facts(Returned, None, true),
            false,
        ),
    ];
    for (name, row, want) in rows {
        assert_eq!(due(at(NOW), *row), *want, "{name}");
    }
}

#[test]
fn the_wait_after_a_failed_read_grows() {
    let failed_at = at(NOW);
    for (count, wait) in [(1, mins(30)), (2, mins(60)), (6, mins(240))] {
        let facts = Facts {
            failures: Failures {
                count,
                last_at: Some(failed_at),
            },
            ..facts(Interest::Continued, Some(60), false)
        };
        let before = later(failed_at, wait - SignedDuration::from_secs(1));
        assert!(
            !due(before, facts),
            "{count} failures: not due before {wait:?}"
        );
        assert!(
            due(later(failed_at, wait), facts),
            "{count} failures: due at {wait:?}"
        );
    }
}

#[test]
fn a_reading_older_than_45_minutes_is_not_shown() {
    let taken_at = at(NOW);
    let reading = Reading {
        taken_at,
        limits: vec![limit(None, Window::Weekly, 40.0, None)],
        refused: None,
    };
    let old = later(taken_at, mins(45) + SignedDuration::from_secs(1));
    assert_eq!(fold(&reading, old), None);
    let shown = fold(&reading, later(taken_at, mins(44))).expect("a reading of 44 minutes");
    assert_eq!(shown.ring.percent, 40);
}

#[test]
fn a_window_past_its_reset_is_dropped() {
    let now = at(NOW);
    let reading = Reading {
        taken_at: now.checked_sub(mins(10)).expect("a time in range"),
        limits: vec![
            limit(None, Window::Weekly, 70.0, Some("2026-12-11T11:59:59Z")),
            limit(None, Window::FiveHour, 20.0, Some("2026-12-11T14:00:00Z")),
        ],
        refused: None,
    };
    let shown = fold(&reading, now).expect("the 5-hour window is still good");
    let windows: Vec<Window> = shown.limits.iter().map(|l| l.window).collect();
    assert_eq!(windows, vec![Window::FiveHour]);
    assert_eq!(
        shown.ring.percent, 20,
        "the ring is not 0 for the dropped window"
    );
    assert!(shown.limits.iter().all(|l| l.used_percent > 0.0));
}

#[test]
fn the_ring_shows_the_highest_weekly_limit() {
    let now = at(NOW);
    let reading = |limits| Reading {
        taken_at: now,
        limits,
        refused: None,
    };
    let weekly = reading(vec![
        limit(Some("flash"), Window::Weekly, 30.0, None),
        limit(Some("pro"), Window::Weekly, 55.5, None),
        limit(Some("pro"), Window::FiveHour, 90.0, None),
    ]);
    let ring = fold(&weekly, now).expect("a reading").ring;
    assert_eq!((ring.percent, ring.group.as_deref()), (55, Some("pro")));
    let long = |used, minutes| Limit {
        minutes: Some(minutes),
        ..limit(None, Window::Other, used, None)
    };
    let no_weekly = reading(vec![
        limit(None, Window::FiveHour, 95.0, None),
        long(10.0, 43_200),
        long(25.0, 43_200),
        long(80.0, 1_440),
    ]);
    assert_eq!(fold(&no_weekly, now).expect("a reading").ring.percent, 25);
}

#[test]
fn the_five_hour_mark_follows_only_the_ring_group() {
    let now = at(NOW);
    let reading = |pro_five_hour| Reading {
        taken_at: now,
        limits: vec![
            limit(Some("pro"), Window::Weekly, 60.0, None),
            limit(Some("pro"), Window::FiveHour, pro_five_hour, None),
            limit(Some("flash"), Window::Weekly, 20.0, None),
            limit(Some("flash"), Window::FiveHour, 100.0, None),
        ],
        refused: None,
    };
    let other_full = fold(&reading(99.0), now).expect("a reading").ring;
    assert!(
        !other_full.five_hour_full,
        "a full 5-hour window of another group"
    );
    assert_eq!(other_full.percent, 60);
    let own_full = fold(&reading(100.0), now).expect("a reading").ring;
    assert!(
        own_full.five_hour_full,
        "the 5-hour window of the ring's group is full"
    );
    assert_eq!(own_full.percent, 60, "the number stays the weekly one");
}

#[tokio::test]
async fn a_failed_read_keeps_the_last_reading() {
    let store = tempfile::tempdir().expect("a temp store");
    let fake = Fake::answering(vec![ok(OK_LINE), ok(FAILED_LINE), ok("")]);
    let runner = runner(&fake, store.path());
    let state = QuotaState::default();
    let taken_at = at(NOW);
    let first = runner.read("codex").await;
    state.record(Agent::Codex, first, taken_at);
    let failed = runner.read("codex").await;
    assert_eq!(failed, Outcome::Failed(Why::Cli(CliFailure::TimedOut)));
    state.record(Agent::Codex, failed, later(taken_at, mins(1)));
    let nothing = runner.read("codex").await;
    assert_eq!(nothing, Outcome::Failed(Why::UnreadableLine));
    state.record(Agent::Codex, nothing, later(taken_at, mins(2)));

    let shown = state.shown(Agent::Codex, later(taken_at, mins(3)));
    let reading = shown.reading.expect("the first reading is kept");
    assert_eq!(reading.taken_at, "2026-12-11T12:00:00Z");
    assert_eq!(reading.ring.percent, 40);
    assert_eq!(reading.limits.len(), 2);
}

/// A log of the warnings written while `run` runs on this thread.
async fn logged<F: std::future::Future>(run: F) -> String {
    let dir = tempfile::tempdir().expect("a temp dir");
    let path = dir.path().join("log.txt");
    let file = std::fs::File::create(&path).expect("the log file");
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || file.try_clone().expect("a second log handle"))
        .with_ansi(false)
        .finish();
    {
        let _guard = tracing::subscriber::set_default(subscriber);
        run.await;
    }
    std::fs::read_to_string(&path).expect("read the log")
}

#[tokio::test]
async fn the_log_of_a_failed_read_names_the_reason_only() {
    let store = tempfile::tempdir().expect("a temp store");
    let fake = Fake::answering(vec![
        Reply {
            code: 2,
            stdout: format!("{MARKER} out"),
            stderr: format!("{MARKER} err"),
        },
        Reply {
            code: 0,
            stdout: format!("{{\"status\":\"ok\",\"agent\":\"{MARKER}\"}}"),
            stderr: format!("{MARKER} err"),
        },
    ]);
    let runner = runner(&fake, store.path());
    let log = logged(async {
        runner.read("codex").await;
        runner.read("codex").await;
    })
    .await;
    let lines: Vec<&str> = log.lines().filter(|l| l.contains("WARN")).collect();
    assert_eq!(lines.len(), 2, "{log}");
    for (line, reason) in lines.iter().zip(["exit_code", "unreadable_line"]) {
        assert!(line.contains("agent=\"codex\""), "{line}");
        assert!(line.contains(&format!("reason=\"{reason}\"")), "{line}");
    }
    assert!(!log.contains(MARKER), "{log}");
}

#[tokio::test]
async fn the_quota_child_runs_in_the_empty_store_folder() {
    let store = tempfile::tempdir().expect("a temp store");
    let folder = store.path().join(RUN_FOLDER).join("codex");
    std::fs::create_dir_all(folder.join("left")).expect("a folder of an earlier read");
    std::fs::write(folder.join("left.txt"), "x").expect("a file of an earlier read");
    let fake = Fake::answering(vec![ok(OK_LINE)]);

    runner(&fake, store.path()).read("codex").await;

    let spawn = (
        "quota read codex --format json".to_owned(),
        folder,
        Vec::new(),
    );
    assert_eq!(fake.spawned(), vec![spawn]);
}

#[tokio::test]
async fn two_agents_read_in_two_different_folders() {
    let store = tempfile::tempdir().expect("a temp store");
    let fake = Fake::answering(vec![ok(OK_LINE), ok(OK_LINE)]);
    let runner = runner(&fake, store.path());

    runner.read("codex").await;
    runner.read("other").await;

    let folders: Vec<_> = fake.spawned().into_iter().map(|(_, cwd, _)| cwd).collect();
    assert_eq!(folders.len(), 2);
    assert_ne!(folders[0], folders[1]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_read_of_an_agent_waits_for_the_first() {
    let store = tempfile::tempdir().expect("a temp store");
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let fake = Arc::new(Fake {
        replies: Mutex::new(vec![ok(OK_LINE), ok(OK_LINE)].into()),
        gate: Some(Arc::clone(&gate)),
        ..Fake::default()
    });
    let runner = runner(&fake, store.path());
    let state = Arc::new(QuotaState::default());
    let now = at(NOW);
    state.asked(now);

    let mut started = state.tick(now, &runner, &[Agent::Codex], &[]);
    let spawned_once = async {
        while fake.spawned().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), spawned_once)
        .await
        .expect("the first read starts its child");
    let next_tick = SignedDuration::try_from(TICK).expect("a short tick");
    started.extend(state.tick(later(now, next_tick), &runner, &[Agent::Codex], &[]));
    let reading_now = state.shown(Agent::Codex, now).reading_now;
    // The gate opens before any assert, so a failure never leaves a child waiting.
    {
        let (open, opened) = &*gate;
        *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        opened.notify_all();
    }
    for task in started {
        task.await.expect("the read task ends");
    }
    assert!(reading_now, "the first read was running at the second tick");
    assert_eq!(fake.spawned().len(), 1, "one child for the two ticks");
    assert!(!state.shown(Agent::Codex, now).reading_now);
}

#[tokio::test]
async fn a_live_console_of_an_agent_counts_as_interest() {
    let store = tempfile::tempdir().expect("a temp store");
    let fake = Fake::answering(vec![ok(OK_LINE)]);
    let runner = runner(&fake, store.path());
    let state = Arc::new(QuotaState::default());
    let now = at(NOW);

    let other_consoles = state.tick_due(now, &runner, &live_agents(["kimi", "console"]));
    assert!(other_consoles.is_empty(), "no Codex console and no request");
    for task in state.tick_due(now, &runner, &live_agents(["kimi", "codex"])) {
        task.await.expect("the read task ends");
    }
    assert_eq!(
        fake.spawned().len(),
        1,
        "a Codex console alone starts a read"
    );
    assert!(state
        .shown(Agent::Codex, Timestamp::now())
        .reading
        .is_some());
}
