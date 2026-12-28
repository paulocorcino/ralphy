use super::super::tests::{desk_with, orphan, spawn, store};
use super::*;

const MAIN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

fn ended(session: SessionId, record: &str, desk: Option<&str>) -> Entry {
    Entry {
        record: Some(record.to_owned()),
        desk: desk.map(str::to_owned),
        session,
        ended: true,
        to_start: true,
        ..orphan(1, 42)
    }
}

fn records(manager: &SessionManager) -> Vec<String> {
    let entries = manager.custody.entries();
    entries.iter().filter_map(|e| e.record.clone()).collect()
}

/// The daemon that has the desk is not asked at a start: its consoles stay, and
/// only it starts them.
#[test]
fn a_start_keeps_the_consoles_of_another_desk_and_starts_none() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids.clone());
    *manager.custody.entries() = vec![
        ended(1, "own", None),
        ended(2, "gone", None),
        ended(3, "theirs", Some(MAIN)),
        ended(4, "both", Some(MAIN)),
    ];
    let screens: Vec<_> = ["gone", "theirs"]
        .map(|r| (r.to_owned(), b"1 1\n".to_vec()))
        .into_iter()
        .zip([2, 3])
        .map(|((record, bytes), session)| (session, record, bytes))
        .collect();
    manager.custody.save_screens(&screens);
    manager.keep_consoles_of(&desk_with(&ids, &["own", "both"]));
    assert_eq!(records(&manager), ["own", "theirs", "both"]);
    let to_start: Vec<_> = manager.records_to_start().into_iter().collect();
    assert_eq!(to_start, ["both", "own"], "the other daemon starts its own");
    let screen = |record: &str| {
        let file = format!("{record}.screen");
        ids.with_file_name("consoles").join(file).exists()
    };
    assert!(!screen("gone"), "a removed console leaves no screen");
    assert!(screen("theirs"));
}

#[test]
fn a_start_keeps_the_newest_consoles_of_other_desks() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids.clone());
    let most = u64::try_from(MOST_OF_OTHER_DESKS).expect("a small number");
    let consoles = (0..most + 2).map(|n| ended(n, &format!("r{n}"), Some(MAIN)));
    *manager.custody.entries() = consoles.collect();
    manager.keep_consoles_of(&desk_with(&ids, &[]));
    let kept = records(&manager);
    assert_eq!(kept.len(), MOST_OF_OTHER_DESKS);
    assert_eq!(kept[0], "r2", "the two oldest went");
}

#[test]
fn the_records_of_a_desk_remove_only_its_own_closed_consoles() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids);
    let mut running = ended(4, "running", Some(MAIN));
    running.ended = false;
    *manager.custody.entries() = vec![
        ended(1, "kept", Some(MAIN)),
        ended(2, "closed", Some(MAIN)),
        ended(3, "own", None),
        running,
        ended(5, "third", Some("another")),
    ];
    manager.keep_of_desk(MAIN, &BTreeSet::from(["kept".to_owned()]));
    assert_eq!(records(&manager), ["kept", "own", "running", "third"]);
}

/// A start of the console on this computer names no desk.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_launch_keeps_the_desk_of_its_record() {
    let (_dir, ids) = store();
    let manager = std::sync::Arc::new(SessionManager::continuing(ids));
    let first = spawn(&manager);
    manager.record_desk(first, MAIN);
    spawn(&manager);
    let entries = manager.custody.entries();
    let desks: Vec<_> = entries.iter().map(|e| e.desk.as_deref()).collect();
    assert_eq!(desks, [Some(MAIN)]);
}
