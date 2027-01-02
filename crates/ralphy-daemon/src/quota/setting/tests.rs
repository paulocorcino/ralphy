//! The `plan_quota` setting: no read runs while it is off, the reply shows no
//! ring, and a change takes hold on the next tick.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};

use crate::dispatch::{Child, Spawner};
use crate::quota::reading::{Limit, Window};
use crate::quota::{Outcome, QuotaState, Runner};
use crate::routes::{answer, QuotaQuery, QuotaShared};
use crate::session::{Agent, SessionManager};

/// A spawner that counts the children asked for and starts none.
#[derive(Default)]
struct Counting(AtomicUsize);

impl Spawner for Arc<Counting> {
    fn spawn(
        &self,
        _program: &OsStr,
        _args: &[&str],
        _cwd: &Path,
        _daemon_id: Option<&str>,
    ) -> anyhow::Result<Box<dyn Child>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        anyhow::bail!("no child in this test")
    }
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a fixed time")
}

fn set_plan_quota(dir: &Path, on: bool) {
    std::fs::write(dir.join("daemon.toml"), format!("plan_quota = {on}\n")).expect("a daemon.toml");
}

fn runner(counting: &Arc<Counting>, store: &Path) -> Arc<Runner> {
    Arc::new(Runner {
        spawner: Arc::new(Arc::clone(counting)),
        exe: OsString::from("ralphy"),
        store: store.to_path_buf(),
    })
}

/// Ten ticks, three hours apart, with a console of Codex on this daemon.
async fn ten_ticks(state: &Arc<QuotaState>, runner: &Arc<Runner>, from: Timestamp) {
    for n in 0..10 {
        let now = from
            .checked_add(SignedDuration::from_hours(3 * n))
            .expect("a time in range");
        for read in state.tick_due(now, runner, &[Agent::Codex]) {
            read.await.expect("the read task ends");
        }
    }
}

#[test]
fn storing_the_setting_keeps_the_other_keys() {
    let dir = tempfile::tempdir().expect("a temp dir");
    std::fs::write(dir.path().join("daemon.toml"), "port = 7261\n").expect("a daemon.toml");
    let setting = super::Setting::beside(dir.path());
    assert!(setting.enabled(), "an absent key is on");

    setting.set(false).expect("the setting is stored");

    assert!(!setting.enabled());
    assert_eq!(
        crate::listen::stored_port(&dir.path().join("daemon.toml")).unwrap(),
        Some(7261)
    );
}

#[tokio::test]
async fn with_plan_quota_off_no_read_out_runs() {
    let dir = tempfile::tempdir().expect("a temp dir");
    set_plan_quota(dir.path(), false);
    let state = Arc::new(QuotaState::default());
    state.attach(dir.path());
    let counting = Arc::new(Counting::default());

    ten_ticks(
        &state,
        &runner(&counting, dir.path()),
        at("2026-12-11T12:00:00Z"),
    )
    .await;

    assert_eq!(counting.0.load(Ordering::SeqCst), 0);
}

#[test]
fn with_plan_quota_off_the_reply_shows_no_ring() {
    let dir = tempfile::tempdir().expect("a temp dir");
    set_plan_quota(dir.path(), false);
    let state = Arc::new(QuotaState::default());
    state.attach(dir.path());
    let q = QuotaShared {
        runs: crate::attention::tick::Runs::default(),
        state,
        runner: None,
        sessions: Arc::new(SessionManager::new()),
        daemon_id: None,
    };
    let reply = answer(&q, &QuotaQuery::default(), at("2026-12-11T12:00:00Z"));
    let value = serde_json::to_value(reply).expect("the reply is JSON");
    assert_eq!(value, serde_json::json!({"enabled": false, "agents": []}));
}

#[tokio::test]
async fn the_plan_quota_setting_is_read_again_each_tick() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let state = Arc::new(QuotaState::default());
    state.attach(dir.path());
    let counting = Arc::new(Counting::default());
    let runner = runner(&counting, dir.path());

    let first = state.tick_due(at("2026-12-11T12:00:00Z"), &runner, &[Agent::Codex]);
    for read in first {
        read.await.expect("the read task ends");
    }
    assert_eq!(counting.0.load(Ordering::SeqCst), 1, "on: the read runs");

    set_plan_quota(dir.path(), false);
    ten_ticks(&state, &runner, at("2026-12-11T18:00:00Z")).await;
    assert_eq!(counting.0.load(Ordering::SeqCst), 1, "off: no new read");
}

#[test]
fn a_read_that_ends_after_the_quota_is_turned_off_is_not_stored() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let state = QuotaState::default();
    state.attach(dir.path());
    let now = at("2026-12-11T12:00:00Z");
    assert!(
        state.lock().start_if_due(Agent::Codex, true, now),
        "a read starts"
    );

    set_plan_quota(dir.path(), false);
    let limit = Limit {
        group: None,
        window: Window::Weekly,
        minutes: Some(10_080),
        used_percent: 40.0,
        resets_at: None,
    };
    state.record(Agent::Codex, Outcome::Reading(vec![limit]), now);

    assert_eq!(state.shown(Agent::Codex, now).reading, None);
    assert!(!dir.path().join(crate::quota::store::FILE).exists());
}
