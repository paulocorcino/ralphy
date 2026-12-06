use super::*;
use crate::desk::{DeskRecord, DeskRect};
use crate::dispatch::{Child, Spawner};
use std::path::PathBuf;

#[test]
fn claim_candidates_skips_forge_slugs_remoteless_and_already_claimed() {
    let memo = heal_memo();
    let rows = [
        (
            "path-abc",
            "path-abc",
            "/a",
            Some("https://github.com/o/a.git"),
        ),
        ("path-def", "path-def", "/d", None),
        (
            "owner/path-utils",
            "owner/path-utils",
            "/u",
            Some("https://github.com/owner/path-utils"),
        ),
        (
            "owner/repo",
            "owner/repo",
            "/r",
            Some("https://github.com/owner/repo"),
        ),
    ];
    let now = Instant::now();
    let first = claim_candidates(&memo, rows.iter().copied(), now);
    assert_eq!(
        first,
        vec![Candidate {
            slug: "path-abc".into(),
            path: "/a".into(),
            remote: "https://github.com/o/a.git".into(),
        }],
        "only the hash key WITH a remote is a candidate"
    );
    assert!(
        claim_candidates(&memo, rows.iter().copied(), now + WAITS[2]).is_empty(),
        "a claimed pair never spawns twice"
    );
    // A DIFFERENT remote on the same hash key is a new fact.
    let changed = [(
        "path-abc",
        "path-abc",
        "/a",
        Some("https://github.com/o/b.git"),
    )];
    assert_eq!(
        claim_candidates(&memo, changed.iter().copied(), now).len(),
        1
    );
}

struct FakeSpawner {
    calls: Mutex<Vec<(Vec<String>, PathBuf)>>,
    code: i32,
}
fn spawner(code: i32) -> FakeSpawner {
    FakeSpawner {
        calls: Mutex::new(Vec::new()),
        code,
    }
}
struct FakeChild(i32);
impl Child for FakeChild {
    fn pid(&self) -> Option<u32> {
        Some(1)
    }
    fn wait(&mut self) -> anyhow::Result<Option<i32>> {
        Ok(Some(self.0))
    }
    fn take_output(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
        None
    }
}
impl Spawner for FakeSpawner {
    fn spawn(
        &self,
        _program: &OsStr,
        args: &[&str],
        cwd: &Path,
        daemon_id: Option<&str>,
    ) -> anyhow::Result<Box<dyn Child>> {
        assert!(daemon_id.is_none(), "a heal carries no daemon id");
        self.calls.lock().unwrap().push((
            args.iter().map(ToString::to_string).collect(),
            cwd.to_path_buf(),
        ));
        Ok(Box::new(FakeChild(self.code)))
    }
}

#[test]
fn heal_spawns_daemon_add_per_candidate() {
    let spawner = spawner(0);
    let (memo, now) = (heal_memo(), Instant::now());
    assert!(
        !heal(&spawner, OsStr::new("ralphy"), &[], &memo, now),
        "nothing to do"
    );
    let todo = vec![
        Candidate {
            slug: "path-a".into(),
            path: "/repo-a".into(),
            remote: "r".into(),
        },
        Candidate {
            slug: "path-b".into(),
            path: "/repo-b".into(),
            remote: "r".into(),
        },
    ];
    assert!(heal(&spawner, OsStr::new("ralphy"), &todo, &memo, now));
    let calls = spawner.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, vec!["daemon", "add", "/repo-a"]);
    assert_eq!(calls[0].1, PathBuf::from("/repo-a"));
    assert_eq!(calls[1].0, vec!["daemon", "add", "/repo-b"]);
    assert!(
        calls
            .iter()
            .all(|(argv, _)| !argv.iter().any(|a| a == "--init")),
        "a heal never initializes a repository"
    );
}

const ROW: [(&str, &str, &str, Option<&str>); 1] =
    [("path-a", "path-a", "/a", Some("https://h/x"))];

#[test]
fn a_failed_heal_is_tried_again_after_its_wait() {
    let (memo, now) = (heal_memo(), Instant::now());
    let todo = claim_candidates(&memo, ROW.iter().copied(), now);
    assert_eq!(todo.len(), 1);
    heal(&spawner(1), OsStr::new("ralphy"), &todo, &memo, now);
    let early = now + Duration::from_secs(59);
    assert_eq!(claim_candidates(&memo, ROW.iter().copied(), early), []);
    let due = claim_candidates(&memo, ROW.iter().copied(), now + WAITS[0]);
    assert_eq!(due, todo, "the pair is a candidate again after its wait");
    heal(
        &spawner(0),
        OsStr::new("ralphy"),
        &due,
        &memo,
        now + WAITS[0],
    );
    let later = now + Duration::from_hours(24);
    assert_eq!(claim_candidates(&memo, ROW.iter().copied(), later), []);
}

#[test]
fn a_heal_that_keeps_failing_warns_once() {
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::WARN)
        .finish();
    let _log = tracing::subscriber::set_default(subscriber);
    tracing::callsite::rebuild_interest_cache();
    let (memo, mut now) = (heal_memo(), Instant::now());
    for _ in 0..3 {
        let todo = claim_candidates(&memo, ROW.iter().copied(), now);
        assert_eq!(todo.len(), 1);
        heal(&spawner(1), OsStr::new("ralphy"), &todo, &memo, now);
        now += WAITS[2];
    }
    let log = String::from_utf8_lossy(&written.0.lock().unwrap()).into_owned();
    assert_eq!(log.matches("WARN").count(), 1, "{log}");
}

#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Written {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

fn record(id: &str, repo: &str) -> DeskRecord {
    DeskRecord {
        id: id.into(),
        repo: repo.into(),
        rect: DeskRect {
            left: 0.0,
            top: 0.0,
            width: 10.0,
            height: 10.0,
        },
        ..DeskRecord::default()
    }
}

/// A card follows its project across a re-key, exactly as a window does:
/// its `repo` is what says which tree `path` is relative to, so a stale
/// slug would point the note verbs at a project that no longer answers.
#[test]
fn rekey_desk_rewrites_a_note_cards_project() {
    let store = DeskStore {
        notes: vec![ralphy_note("n1", "path-abc"), ralphy_note("n2", "o/other")],
        ..DeskStore::default()
    };
    let aliases: BTreeMap<String, String> = [("path-abc".to_owned(), "o/r".to_owned())]
        .into_iter()
        .collect();
    let out = rekey_desk(store, &aliases);
    assert_eq!(out.notes[0].repo, "o/r");
    assert_eq!(out.notes[1].repo, "o/other");
}

fn ralphy_note(id: &str, repo: &str) -> crate::desk::DeskNote {
    crate::desk::DeskNote {
        id: id.into(),
        repo: repo.into(),
        path: "a.note".into(),
        ..crate::desk::DeskNote::default()
    }
}

#[test]
fn rekey_desk_rewrites_windows_and_checkouts_and_canonical_wins() {
    let mut store = DeskStore {
        windows: vec![record("w1", "path-abc"), record("w2", "o/other")],
        ..DeskStore::default()
    };
    store
        .checkouts
        .insert("path-abc".into(), "stale-tree".into());
    store.checkouts.insert("o/r".into(), "live-tree".into());
    store
        .checkouts
        .insert("path-solo".into(), "solo-tree".into());
    let aliases: BTreeMap<String, String> = [
        ("path-abc".to_owned(), "o/r".to_owned()),
        ("path-solo".to_owned(), "o/solo".to_owned()),
    ]
    .into_iter()
    .collect();

    let out = rekey_desk(store.clone(), &aliases);
    assert_eq!(out.windows[0].repo, "o/r", "a stale record follows the key");
    assert_eq!(
        out.windows[1].repo, "o/other",
        "an unrelated record is untouched"
    );
    assert_eq!(
        out.checkouts.get("o/r").map(String::as_str),
        Some("live-tree"),
        "the canonical selection wins the collision"
    );
    assert_eq!(
        out.checkouts.get("o/solo").map(String::as_str),
        Some("solo-tree")
    );
    assert!(!out.checkouts.contains_key("path-abc"));
    assert!(!out.checkouts.contains_key("path-solo"));

    assert_eq!(
        rekey_desk(store.clone(), &BTreeMap::new()),
        store,
        "no aliases, no change"
    );
}

#[test]
fn claim_candidates_skips_an_entry_whose_project_is_a_forge_slug() {
    let memo = heal_memo();
    let rows = [("path-abc", "o/r", "/a", Some("https://github.com/o/r.git"))];
    assert_eq!(
        claim_candidates(&memo, rows.iter().copied(), Instant::now()),
        []
    );
}
