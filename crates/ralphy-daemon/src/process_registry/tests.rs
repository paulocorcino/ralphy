use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use super::*;

/// A container whose members a test sets: `(pid, creation time)` pairs.
#[derive(Default)]
struct Fake {
    alive: Mutex<Vec<(u32, u64)>>,
    parents: Mutex<HashMap<u32, u32>>,
    totals: Mutex<Totals>,
    activity: Mutex<Activity>,
    totals_read: AtomicUsize,
}

impl Fake {
    fn set(&self, alive: &[(u32, u64)]) {
        *self.alive.lock().unwrap() = alive.to_vec();
    }
}

impl Members for Fake {
    fn members(&self) -> io::Result<Vec<u32>> {
        Ok(self.alive.lock().unwrap().iter().map(|m| m.0).collect())
    }

    fn facts(&self, pids: &[u32]) -> Vec<ProcessFacts> {
        let alive = self.alive.lock().unwrap();
        let parents = self.parents.lock().unwrap();
        pids.iter()
            .map(|&pid| {
                let mut facts = ProcessFacts::unknown(pid);
                facts.created = alive.iter().find(|m| m.0 == pid).map(|m| m.1);
                facts.parent = parents.get(&pid).copied();
                facts
            })
            .collect()
    }

    fn totals(&self) -> Totals {
        self.totals_read.fetch_add(1, Ordering::SeqCst);
        *self.totals.lock().unwrap()
    }

    fn activity(&self) -> Activity {
        self.activity.lock().unwrap().clone()
    }
}

/// A registry that keeps console 7, whose container holds `alive`.
fn registry(alive: &[(u32, u64)]) -> (Registry, Arc<Fake>) {
    registry_in(ContainerMode::Job, alive, &[])
}

/// A registry that keeps console 7 in `mode`, whose container holds `alive`
/// with the `(child, parent)` pairs of `parents`.
fn registry_in(
    mode: ContainerMode,
    alive: &[(u32, u64)],
    parents: &[(u32, u32)],
) -> (Registry, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    fake.set(alive);
    *fake.parents.lock().unwrap() = parents.iter().copied().collect();
    let registry = Registry::default();
    let members: Arc<dyn Members> = Arc::<Fake>::clone(&fake);
    registry.register(7, mode, members);
    (registry, fake)
}

/// `(pid, created, left)` of each row of console 7.
fn rows(registry: &Registry) -> Vec<(u32, Option<u64>, bool)> {
    registry.lock()[&7]
        .rows
        .iter()
        .map(|r| (r.pid, r.created, r.left_at.is_some()))
        .collect()
}

#[test]
fn a_resync_enters_and_leaves_rows() {
    let (registry, fake) = registry(&[(10, 100), (11, 110)]);
    fake.set(&[(11, 110), (12, 120)]);
    registry.resync(7);
    assert_eq!(
        rows(&registry),
        [
            (10, Some(100), true),
            (11, Some(110), false),
            (12, Some(120), false)
        ]
    );
}

#[test]
fn a_resync_twice_changes_nothing() {
    let (registry, fake) = registry(&[(10, 100)]);
    fake.set(&[(11, 110), (12, 120)]);
    registry.resync(7);
    let once = registry.lock()[&7].rows.clone();
    registry.resync(7);
    assert_eq!(registry.lock()[&7].rows, once);
}

#[test]
fn a_member_the_events_missed_appears_at_the_resync() {
    let (registry, fake) = registry(&[]);
    fake.set(&[(10, 100), (11, 110)]);
    registry.on_event(7, MemberEvent::Entered(10));
    assert_eq!(rows(&registry), [(10, Some(100), false)]);
    registry.resync(7);
    assert_eq!(
        rows(&registry),
        [(10, Some(100), false), (11, Some(110), false)]
    );
    assert_eq!(registry.summary(7).map(|s| s.count), Some(2));
}

#[test]
fn a_fact_not_read_is_null_in_the_summary() {
    let (registry, _fake) = registry(&[(10, 100)]);
    let summary = registry.summary(7).expect("console 7 is kept");
    let wire = serde_json::to_value(&summary).unwrap();
    for fact in ["memory", "commit", "cpu_ms", "work"] {
        assert!(wire[fact].is_null(), "{fact} in {wire}");
    }
    assert_eq!(wire["mode"], "job", "{wire}");
    assert_eq!(wire["count"], 1, "{wire}");
}

#[test]
fn a_retired_console_leaves_the_registry() {
    let (registry, _fake) = registry(&[(10, 100)]);
    registry.remove(7);
    registry.resync_all();
    registry.on_event(7, MemberEvent::Entered(10));
    assert!(registry.summary(7).is_none());
    assert!(registry.lock().is_empty());
}

#[test]
fn a_reused_pid_is_a_new_row() {
    let (registry, fake) = registry(&[(10, 100)]);
    fake.set(&[(10, 200)]);
    registry.resync(7);
    assert_eq!(
        rows(&registry),
        [(10, Some(100), true), (10, Some(200), false)]
    );
    fake.set(&[(10, 300)]);
    registry.on_event(7, MemberEvent::Entered(10));
    assert_eq!(
        rows(&registry),
        [
            (10, Some(100), true),
            (10, Some(200), true),
            (10, Some(300), false)
        ]
    );
}

const EVERY_2S: Observer = Observer {
    every: Duration::from_secs(2),
    metrics: Metrics {
        totals: true,
        per_process: false,
    },
};

#[tokio::test(start_paused = true)]
async fn the_first_observer_starts_sampling_and_the_last_stops_it() {
    let (registry, fake) = registry(&[(10, 100)]);
    let registry = Arc::new(registry);
    let reads = || fake.totals_read.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert_eq!(reads(), 0, "no observer, no sample");
    let first = registry.observe(EVERY_2S);
    let second = registry.observe(EVERY_2S);
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(reads() >= 2, "sampled {} times", reads());
    drop(first);
    tokio::time::sleep(Duration::from_secs(5)).await;
    let before_last = reads();
    assert!(
        before_last >= 4,
        "one guard left still samples: {before_last}"
    );
    drop(second);
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!(reads(), before_last, "the last guard stopped the sampler");
}

#[tokio::test(start_paused = true)]
async fn the_sampler_runs_at_the_smallest_interval() {
    let reads = Arc::new(AtomicUsize::new(0));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (r, a) = (Arc::clone(&reads), Arc::clone(&asked));
    let observers = Observers::new(Arc::new(move |metrics| {
        r.fetch_add(1, Ordering::SeqCst);
        a.lock().unwrap().push(metrics);
    }));
    let policy = observers.acquire(Observer {
        every: Duration::from_secs(60),
        metrics: Metrics {
            totals: true,
            per_process: false,
        },
    });
    let view = observers.acquire(Observer {
        every: Duration::from_secs(2),
        metrics: Metrics {
            totals: false,
            per_process: true,
        },
    });
    let plan = observers.running().expect("the sampler runs");
    assert_eq!(plan.every, Duration::from_secs(2));
    assert_eq!(plan.metrics, Metrics::ALL);
    tokio::time::sleep(Duration::from_millis(9_500)).await;
    let reads = reads.load(Ordering::SeqCst);
    assert!((5..=6).contains(&reads), "{reads} samples in 9.5 s");
    assert!(asked.lock().unwrap().iter().all(|m| *m == Metrics::ALL));
    drop(view);
    let plan = observers.running().expect("the policy still observes");
    assert_eq!(plan.every, Duration::from_secs(60));
    drop(policy);
}

/// One sample of console 7 whose agent ran one turn from 1 000 to 2 000 ms.
fn work_after_one_turn(alive: &[(u32, u64)], parents: &[(u32, u32)]) -> Option<u32> {
    let (registry, fake) = registry_in(ContainerMode::Job, alive, parents);
    fake.activity.lock().unwrap().turns = Some(Turns {
        list: vec![Turn {
            start: 1_000,
            end: Some(2_000),
        }],
        dropped: false,
    });
    registry.sample_once(7);
    registry.summary(7).and_then(|s| s.work)
}

#[test]
fn a_process_left_running_after_its_turn_is_work() {
    // 10 is the launcher, 11 the agent, 12 a dev server the turn started.
    let work = work_after_one_turn(&[(10, 100), (11, 200), (12, 1_500)], &[(11, 10), (12, 11)]);
    assert_eq!(work, Some(1));
}

#[test]
fn a_process_born_outside_a_turn_is_agent() {
    let work = work_after_one_turn(
        &[(10, 100), (11, 200), (12, 500), (13, 2_500)],
        &[(11, 10), (12, 11), (13, 11)],
    );
    assert_eq!(work, Some(0));
}

#[test]
fn without_a_turn_source_a_child_is_work() {
    let (registry, _fake) = registry_in(
        ContainerMode::Cgroup,
        &[(10, 100), (11, 1_500)],
        &[(11, 10)],
    );
    registry.sample_once(7);
    assert_eq!(registry.summary(7).and_then(|s| s.work), Some(1));
}

#[test]
fn a_sample_fills_the_summary() {
    let (registry, fake) = registry(&[(10, 100)]);
    *fake.totals.lock().unwrap() = Totals {
        cpu_ms: Some(70),
        io_bytes: Some(80),
        memory: Some(5_000),
        commit: Some(6_000),
    };
    let input = now() + 1_000;
    fake.activity.lock().unwrap().last_input = Some(input);
    registry.sample_once(7);
    let summary = registry.summary(7).expect("console 7 is kept");
    assert_eq!(summary.memory, Some(5_000));
    assert_eq!(summary.commit, Some(6_000));
    assert_eq!(summary.cpu_ms, Some(70));
    assert_eq!(summary.work, Some(0));
    assert!(summary.last_activity >= Some(input), "{summary:?}");
}

/// A reading for one request, with no observer that samples again.
#[test]
fn a_resync_corrects_the_work_count_of_an_old_sample() {
    let alive = [(10, 100), (11, 1_500)];
    let (registry, fake) = registry_in(ContainerMode::Cgroup, &alive, &[(11, 10)]);
    registry.sample_once(7);
    let work = || registry.summary(7).and_then(|s| s.work);
    assert_eq!(work(), Some(1));
    fake.set(&[(10, 100)]);
    registry.resync(7);
    assert_eq!(work(), Some(0));
}
