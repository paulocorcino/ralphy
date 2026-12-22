//! The lock of a read-out: it holds across ticks and restarts, lifts on a new
//! version of the CLI, and is stored owner-only.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::{file, Lock, VersionSource};
use crate::quota::reading::LockReason;
use crate::quota::runner::Runner;
use crate::quota::tests::{at, later, mins, ok, runner, Fake, NOW};
use crate::quota::QuotaState;
use crate::session::Agent;

const LOCKED_LINE: &str = concat!(
    r#"{"status":"locked","agent":"claude","reason":"spent","#,
    r#""version":"2.1.332 (Claude Code)"}"#
);
const UNNAMED_LINE: &str =
    r#"{"status":"locked","agent":"claude","reason":"spent","version":null}"#;
const OLD: &str = "2.1.332 (Claude Code)";

type Version = Arc<Mutex<String>>;

fn installed(version: &Version) -> VersionSource {
    let version = Arc::clone(version);
    VersionSource::new(move |_| {
        Some(
            version
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        )
    })
}

fn state_in(store: &Path, version: &Version) -> Arc<QuotaState> {
    let state = Arc::new(QuotaState::default());
    state.attach_with(store, installed(version));
    state
}

/// One tick of the Claude read, with a Claude console live; the reads end.
async fn tick(state: &Arc<QuotaState>, runner: &Arc<Runner>, now: jiff::Timestamp) {
    let reads = state.tick(now, runner, &[Agent::Claude], &[Agent::Claude]);
    for read in reads {
        read.await.expect("the read task ends");
    }
}

#[tokio::test]
async fn a_locked_claude_read_out_waits_for_a_new_version() {
    let store = tempfile::tempdir().expect("a temp store");
    let version: Version = Arc::new(Mutex::new(OLD.to_owned()));
    let state = state_in(store.path(), &version);
    let fake = Fake::answering(vec![ok(LOCKED_LINE)]);
    let runner = runner(&fake, store.path());
    let start = at(NOW);

    tick(&state, &runner, start).await;
    for n in 1..=10 {
        tick(&state, &runner, later(start, mins(20 * n))).await;
    }
    assert_eq!(
        fake.spawned().len(),
        1,
        "no child while the version is the same"
    );

    *version.lock().unwrap_or_else(PoisonError::into_inner) = "2.1.333 (Claude Code)".into();
    tick(&state, &runner, later(start, mins(300))).await;
    assert_eq!(fake.spawned().len(), 2, "a new version reads again");
    assert!(
        !file(store.path(), "claude").exists(),
        "the lock file is lifted"
    );
}

#[tokio::test]
async fn the_claude_lock_survives_a_restart() {
    let store = tempfile::tempdir().expect("a temp store");
    let version: Version = Arc::new(Mutex::new(OLD.to_owned()));
    let first = Fake::answering(vec![ok(LOCKED_LINE)]);
    let start = at(NOW);
    tick(
        &state_in(store.path(), &version),
        &runner(&first, store.path()),
        start,
    )
    .await;
    assert_eq!(first.spawned().len(), 1);

    let restarted = Fake::answering(Vec::new());
    let state = state_in(store.path(), &version);
    tick(
        &state,
        &runner(&restarted, store.path()),
        later(start, mins(60)),
    )
    .await;
    assert!(
        restarted.spawned().is_empty(),
        "the new state keeps the lock"
    );
}

#[tokio::test]
async fn the_claude_lock_file_is_owner_only() {
    let store = tempfile::tempdir().expect("a temp store");
    let version: Version = Arc::new(Mutex::new(OLD.to_owned()));
    let fake = Fake::answering(vec![ok(LOCKED_LINE)]);
    tick(
        &state_in(store.path(), &version),
        &runner(&fake, store.path()),
        at(NOW),
    )
    .await;

    let path = file(store.path(), "claude");
    assert!(crate::owner_only::is_owner_only(&path).expect("the mode is readable"));
    let text = std::fs::read_to_string(&path).expect("the lock file");
    let stored: Lock = serde_json::from_str(&text).expect("a lock");
    assert_eq!(stored.version.as_deref(), Some(OLD));
    assert_eq!(stored.reason, LockReason::Spent);
}

#[test]
fn a_lock_holds_unless_another_version_is_read() {
    let lock =
        |version: Option<&str>| Lock::new(version.map(str::to_owned), LockReason::Spent, at(NOW));
    let rows = [
        (Some("1"), Some("1"), true),
        (Some("1"), Some("2"), false),
        (Some("1"), None, true),
        (None, None, true),
        (None, Some("1"), false),
    ];
    for (locked, current, holds) in rows {
        assert_eq!(
            lock(locked).holds(current),
            holds,
            "{locked:?} read {current:?}"
        );
    }
}

#[test]
fn a_lock_for_a_failure_with_no_cost_does_not_hold() {
    for reason in [LockReason::Unreadable, LockReason::TimedOut] {
        let lock = Lock::new(Some("1".to_owned()), reason, at(NOW));
        assert!(!lock.holds(Some("1")), "{reason:?}");
    }
    let lock = Lock::new(Some("1".to_owned()), LockReason::NotLocal, at(NOW));
    assert!(lock.holds(Some("1")));
}

#[tokio::test]
async fn a_lock_with_no_version_takes_the_one_the_daemon_reads() {
    let store = tempfile::tempdir().expect("a temp store");
    let version: Version = Arc::new(Mutex::new(OLD.to_owned()));
    let state = state_in(store.path(), &version);
    let fake = Fake::answering(vec![ok(UNNAMED_LINE)]);
    let runner = runner(&fake, store.path());
    let start = at(NOW);

    tick(&state, &runner, start).await;
    tick(&state, &runner, later(start, mins(60))).await;
    assert_eq!(
        fake.spawned().len(),
        1,
        "the lock holds on the same version"
    );
    let text = std::fs::read_to_string(file(store.path(), "claude")).expect("the lock file");
    let stored: Lock = serde_json::from_str(&text).expect("a lock");
    assert_eq!(stored.version.as_deref(), Some(OLD));
}

#[tokio::test]
async fn a_version_that_does_not_answer_holds_no_read_of_another_agent() {
    let store = tempfile::tempdir().expect("a temp store");
    let held = Lock::new(Some(OLD.to_owned()), LockReason::Spent, at(NOW));
    super::save(&file(store.path(), "claude"), &held).expect("the lock is stored");
    let fake = Fake::answering(Vec::new());
    let seen = Arc::new(AtomicBool::new(false));
    let source = {
        let (fake, seen) = (Arc::clone(&fake), Arc::clone(&seen));
        VersionSource::new(move |_| {
            // The reader waits for the other agent's read to start.
            for _ in 0..500 {
                if !fake.spawned().is_empty() {
                    seen.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Some(OLD.to_owned())
        })
    };
    let state = Arc::new(QuotaState::default());
    state.attach_with(store.path(), source);

    let reads = state.tick(
        at(NOW),
        &runner(&fake, store.path()),
        &[Agent::Claude, Agent::Codex],
        &[Agent::Codex],
    );
    for read in reads {
        read.await.expect("the read task ends");
    }
    assert!(
        seen.load(Ordering::SeqCst),
        "the other agent's read starts while the version is read"
    );
}
