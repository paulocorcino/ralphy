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

fn set(records: &[&str]) -> BTreeSet<String> {
    records.iter().map(|r| (*r).to_owned()).collect()
}

fn records(manager: &SessionManager) -> Vec<String> {
    let entries = manager.custody.entries();
    entries.iter().filter_map(|e| e.record.clone()).collect()
}

/// The daemon that has the desk is not asked at a start: its consoles stay, and
/// this daemon starts them.
#[test]
fn a_start_keeps_the_consoles_of_another_desk_and_their_start() {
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
    assert_eq!(to_start, ["both", "own", "theirs"]);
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
    manager.keep_of_desk(MAIN, &set(&["kept"]), None);
    assert_eq!(records(&manager), ["kept", "own", "running", "third"]);
}

/// A start of the console on this computer names no desk.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_launch_keeps_what_the_other_desk_said() {
    let (_dir, ids) = store();
    let manager = std::sync::Arc::new(SessionManager::continuing(ids));
    let first = spawn(&manager);
    manager.record_desk(first, MAIN, Some("Reviewer"));
    manager.keep_of_desk(MAIN, &set(&["rec-1"]), Some(&set(&["rec-1"])));
    spawn(&manager);
    assert_eq!(always_on(&manager), ["rec-1"]);
    let entries = manager.custody.entries();
    let kept: Vec<_> = entries
        .iter()
        .map(|e| (e.desk.as_deref(), e.name.as_deref()))
        .collect();
    assert_eq!(
        kept,
        [(Some(MAIN), Some("Reviewer"))],
        "the name as it was given"
    );
}

fn always_on(manager: &SessionManager) -> Vec<String> {
    let entries = manager.custody.entries();
    let on = entries.iter().filter(|e| e.other_desks.always_on());
    on.filter_map(|e| e.record.clone()).collect()
}

#[test]
fn a_desk_says_which_of_its_consoles_are_always_on() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids.clone());
    *manager.custody.entries() = vec![
        ended(1, "a", Some(MAIN)),
        ended(2, "b", Some(MAIN)),
        ended(3, "third", Some("another")),
        ended(4, "own", None),
    ];
    let all = set(&["a", "b", "third", "own"]);
    manager.keep_of_desk(MAIN, &all, Some(&all));
    assert_eq!(always_on(&manager), ["a", "b", "third", "own"]);
    // An older daemon does not say, and another desk speaks for itself only.
    manager.keep_of_desk(MAIN, &all, None);
    manager.keep_of_desk("another", &all, Some(&set(&[])));
    assert_eq!(always_on(&manager), ["a", "b", "third", "own"]);
    manager.keep_of_desk(MAIN, &all, Some(&set(&["b"])));
    assert_eq!(always_on(&manager), ["b"]);
    let next = SessionManager::continuing(ids);
    assert_eq!(always_on(&next), ["b"], "it stays after a restart");
}

/// No launch said which desk has it: an older daemon opened it, or its page did.
#[test]
fn a_console_of_no_desk_stays_and_starts_for_the_desk_that_says_always_on() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids.clone());
    let mut shell = ended(2, "shell", None);
    shell.kind = "console".to_owned();
    *manager.custody.entries() = vec![ended(1, "found", None), shell];
    let both = set(&["found", "shell"]);
    manager.keep_of_desk(MAIN, &both, Some(&both));
    manager.keep_consoles_of(&desk_with(&ids, &[]));
    let waiting = manager.to_start_for_other_desks();
    let waiting: Vec<_> = waiting
        .iter()
        .map(|w| (w.record.id.as_str(), w.desk.as_str()))
        .collect();
    assert_eq!(waiting, [("found", MAIN)], "an agent only");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_desk_that_closed_a_console_ends_only_the_one_that_started_by_itself() {
    let (_dir, ids) = store();
    let manager = std::sync::Arc::new(SessionManager::continuing(ids));
    let id = spawn(&manager);
    manager.record_desk(id, MAIN, None);
    let live = || manager.list().iter().any(|s| s.id == id);
    // A list from before the launch.
    manager.keep_of_desk(MAIN, &set(&[]), None);
    assert!(live(), "a console that the operator just opened stays");
    manager.wait_for_its_desk("rec-1");
    manager.keep_of_desk(MAIN, &set(&["rec-1"]), None);
    manager.keep_of_desk(MAIN, &set(&[]), None);
    assert!(live(), "the desk said that it has the console");
    manager.wait_for_its_desk("rec-1");
    manager.keep_of_desk(MAIN, &set(&[]), None);
    assert!(!live(), "the desk closed it while this daemon was off");
    let id = spawn(&manager);
    manager.record_desk(id, MAIN, None);
    manager.wait_for_its_desk("rec-1");
    let opened = spawn(&manager);
    manager.keep_of_desk(MAIN, &set(&[]), None);
    let live = manager.list().iter().any(|s| s.id == opened);
    assert!(live, "the operator opened it again");
}
