use std::sync::Mutex;

use super::*;

/// A container whose members a test sets: `(pid, creation time)` pairs.
#[derive(Default)]
struct Fake {
    alive: Mutex<Vec<(u32, u64)>>,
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
        pids.iter()
            .map(|&pid| {
                let mut facts = ProcessFacts::unknown(pid);
                facts.created = alive.iter().find(|m| m.0 == pid).map(|m| m.1);
                facts
            })
            .collect()
    }
}

/// A registry that keeps console 7, whose container holds `alive`.
fn registry(alive: &[(u32, u64)]) -> (Registry, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    fake.set(alive);
    let registry = Registry::default();
    let members: Arc<dyn Members> = Arc::<Fake>::clone(&fake);
    registry.register(7, ContainerMode::Job, members);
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
