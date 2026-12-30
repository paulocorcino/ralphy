use std::sync::Mutex;

use tokio::sync::watch;

use super::super::agent_launch::is_closed;
use super::*;

fn agent(id: &str, always_on: bool, daemon_id: Option<&str>) -> DeskRecord {
    DeskRecord {
        id: id.to_owned(),
        repo: "owner/r".to_owned(),
        agent: "claude".to_owned(),
        kind: "agent".to_owned(),
        always_on,
        daemon_id: daemon_id.map(str::to_owned),
        ..DeskRecord::default()
    }
}

fn here(record: DeskRecord) -> Waiting {
    Waiting {
        record,
        elsewhere: None,
    }
}

fn shell(id: &str) -> DeskRecord {
    DeskRecord {
        agent: "console".to_owned(),
        kind: "console".to_owned(),
        repo: "~".to_owned(),
        ..agent(id, true, None)
    }
}

fn save_desk(dir: &Path, windows: Vec<DeskRecord>) {
    let desk = DeskStore {
        windows,
        ..DeskStore::default()
    };
    desk::save_to(&desk, &dir.join("desk.toml")).expect("the desk is written");
}

/// A record in which each console of `active` ran when its daemon stopped, with
/// no conversation, after `unsettled` starts that did not settle.
fn save_custody(dir: &Path, active: &[&str], unsettled: u32) {
    let entry = |record: &&str| {
        serde_json::json!({
            "record": record, "session": 1, "repo": "owner/r", "agent": "claude",
            "kind": "agent", "checkout": null, "environment": null, "root": null,
            "screen": false, "ended": false,
        })
    };
    let consoles: Vec<_> = active.iter().map(entry).collect();
    let file = serde_json::json!({
        "version": 1, "consoles": consoles, "unsettled_starts": unsettled,
    });
    std::fs::create_dir_all(dir.join("consoles")).expect("the consoles folder");
    std::fs::write(custody_file(dir), file.to_string()).expect("the record is written");
}

fn custody_file(dir: &Path) -> PathBuf {
    dir.join("consoles").join("custody.json")
}

fn unsettled_starts(dir: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(custody_file(dir)).expect("the record");
    let file: serde_json::Value = serde_json::from_str(&text).expect("the record parses");
    file["unsettled_starts"].clone()
}

/// An automatic start with its files in `dir`, and the sender of its stop.
fn pass_in(dir: &Path) -> (StartPass, watch::Sender<bool>) {
    let (stop, shutdown) = watch::channel(false);
    let ids = dir.join("daemon-session-id");
    let host = SessionHost {
        peers_dir: dir.join("peers"),
        identity: crate::identity::LiveIdentity::new(None, dir.join("daemon.toml")),
        environment: "Test".to_owned(),
        bound_port: 0,
        sessions: Arc::new(session::SessionManager::continuing(ids)),
        registry_path: dir.join("repos.toml"),
        containers: crate::containers::Containers::new(
            dir,
            ralphy_containers::EngineSearch::default(),
        ),
        shutdown,
    };
    let pass = StartPass {
        desk_path: dir.join("desk.toml"),
        host,
        audit: Arc::new(Audit::in_dir(None)),
    };
    (pass, stop)
}

/// Run the pass with starts that all go well; each start asked for, with
/// whether it only continues.
async fn starts_of(pass: &StartPass) -> Vec<(String, bool)> {
    let asked = Mutex::new(Vec::new());
    let start = |query: SessionQuery| {
        let id = query.record.clone().unwrap_or_default();
        asked.lock().unwrap().push((id, query.continue_only));
        std::future::ready(Ok(()))
    };
    pass.run(start, Duration::ZERO).await;
    asked.into_inner().unwrap()
}

fn starts(of: &[(&str, bool)]) -> Vec<(String, bool)> {
    of.iter()
        .map(|(id, only)| ((*id).to_owned(), *only))
        .collect()
}

fn marks(pass: &StartPass) -> Vec<String> {
    pass.host.sessions.records_to_start().into_iter().collect()
}

#[test]
fn only_the_agents_of_this_daemon_with_no_session_wait_for_a_start() {
    let desk = DeskStore {
        windows: vec![
            agent("ran", false, None),
            agent("inactive", false, None),
            agent("peer", true, Some("01PEER")),
            agent("mine", true, Some("01ME")),
            shell("shell"),
            agent("always", true, None),
        ],
        ..DeskStore::default()
    };
    let ran = |id: &str| id != "inactive";
    let waiting = waiting_records(&desk, Some("01ME"), &[], ran);
    let ids: Vec<&str> = waiting.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["mine", "always", "ran"], "Always on goes first");
}

#[tokio::test]
async fn the_consoles_that_were_active_only_continue() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["ran", "always"], 0);
    let desk = vec![agent("ran", false, None), agent("always", true, None)];
    save_desk(dir.path(), desk);
    let (pass, _stop) = pass_in(dir.path());
    assert_eq!(unsettled_starts(dir.path()), 1);
    assert_eq!(
        starts_of(&pass).await,
        starts(&[("always", false), ("ran", true)])
    );
    assert_eq!(unsettled_starts(dir.path()), 0, "the start went well");
}

#[tokio::test]
async fn with_the_switch_off_only_always_on_starts_and_no_mark_stays() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["ran"], 0);
    let desk = vec![agent("ran", false, None), agent("always", true, None)];
    save_desk(dir.path(), desk);
    automatic_start::turn(dir.path(), false).expect("the setting is stored");
    let (pass, _stop) = pass_in(dir.path());
    assert_eq!(starts_of(&pass).await, starts(&[("always", false)]));
    assert_eq!(marks(&pass), [""; 0]);
}

#[tokio::test]
async fn after_two_starts_that_did_not_settle_nothing_starts_and_the_marks_stay() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["ran"], 2);
    let desk = vec![agent("ran", false, None), agent("always", true, None)];
    save_desk(dir.path(), desk);
    let (pass, _stop) = pass_in(dir.path());
    assert_eq!(starts_of(&pass).await, starts(&[]));
    assert_eq!(marks(&pass), ["ran"]);
    let (next, _stop) = pass_in(dir.path());
    assert_eq!(starts_of(&next).await.len(), 2, "this start settled");
}

/// The first start closes the second console and does not go well.
#[tokio::test]
async fn the_desk_is_read_again_before_each_start() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["a", "b", "c"], 0);
    let desk = ["a", "b", "c"].map(|id| agent(id, false, None));
    save_desk(dir.path(), desk.to_vec());
    let (pass, _stop) = pass_in(dir.path());
    let asked = Mutex::new(Vec::new());
    let start = |query: SessionQuery| {
        let id = query.record.unwrap_or_default();
        let first = id == "a";
        if first {
            save_desk(dir.path(), vec![desk[0].clone(), desk[2].clone()]);
        }
        asked.lock().unwrap().push(id);
        std::future::ready(if first { Err("no".to_owned()) } else { Ok(()) })
    };
    pass.run(start, Duration::ZERO).await;
    assert_eq!(asked.into_inner().unwrap(), ["a", "c"]);
    assert_eq!(
        marks(&pass),
        ["b", "c"],
        "a start that failed is not tried again"
    );
}

#[tokio::test]
async fn a_stop_during_a_start_leaves_the_other_consoles_for_the_next_daemon() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["a", "b"], 0);
    let desk = ["a", "b"].map(|id| agent(id, false, None));
    save_desk(dir.path(), desk.to_vec());
    let (pass, stop) = pass_in(dir.path());
    let start = |_| {
        stop.send_replace(true);
        // The turn of this start in the queue never comes.
        std::future::pending()
    };
    let run = pass.run(start, Duration::ZERO);
    let ended = tokio::time::timeout(Duration::from_secs(10), run).await;
    assert!(ended.is_ok(), "the stop ends the automatic start");
    assert_eq!(marks(&pass), ["a", "b"]);
}

/// A project folder, so only the conversation and the desk decide the launch.
fn save_project(dir: &Path) {
    let folder = dir.join("project");
    std::fs::create_dir(&folder).expect("the project folder");
    let folder = serde_json::to_string(&folder).expect("a path");
    let text = format!("[repos.\"owner/r\"]\npath = {folder}\n");
    std::fs::write(dir.join("repos.toml"), text).expect("the registry");
}

#[tokio::test]
async fn a_console_that_cannot_continue_or_was_closed_starts_no_agent() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_project(dir.path());
    save_custody(dir.path(), &["ran"], 0);
    let ran = agent("ran", false, None);
    save_desk(dir.path(), vec![ran.clone()]);
    let (pass, _stop) = pass_in(dir.path());
    let refused = pass.start(pass.query(&here(ran))).await;
    let nothing = "this console has no conversation that can continue";
    assert_eq!(refused, Err(nothing.to_owned()));

    // Closed while its start waited: the pass read the desk before.
    let closed = pass
        .start(pass.query(&here(agent("gone", true, None))))
        .await;
    assert_eq!(closed, Err("the console was closed".to_owned()));
    assert_eq!(pass.host.sessions.list().len(), 0);
}

const MAIN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// Say in the record that the consoles of `theirs` are on the desk of another
/// daemon, and that the ones of `on` are Always on there.
fn give_to_another_desk(dir: &Path, theirs: &[&str], on: &[&str]) {
    let text = std::fs::read_to_string(custody_file(dir)).expect("the record");
    let mut file: serde_json::Value = serde_json::from_str(&text).expect("it parses");
    let is_in = |set: &[&str], c: &serde_json::Value| set.iter().any(|r| c["record"] == *r);
    for console in file["consoles"].as_array_mut().expect("the consoles") {
        if is_in(theirs, console) {
            console["desk"] = MAIN.into();
        }
        if is_in(on, console) {
            console["always_on_by"] = serde_json::json!([MAIN]);
        }
    }
    std::fs::write(custody_file(dir), file.to_string()).expect("the record is written");
}

#[tokio::test]
async fn the_consoles_of_another_desk_start_after_the_own_ones() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["theirs", "their-on", "own"], 0);
    give_to_another_desk(dir.path(), &["theirs", "their-on"], &["their-on"]);
    save_desk(dir.path(), vec![agent("own", false, None)]);
    let (pass, _stop) = pass_in(dir.path());
    let started = starts_of(&pass).await;
    let wanted = [("own", true), ("their-on", false), ("theirs", true)];
    assert_eq!(started, starts(&wanted));
}

#[tokio::test]
async fn with_the_switch_off_only_always_on_of_another_desk_starts() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["theirs", "their-on"], 0);
    give_to_another_desk(dir.path(), &["theirs", "their-on"], &["their-on"]);
    automatic_start::turn(dir.path(), false).expect("the setting is stored");
    let (pass, _stop) = pass_in(dir.path());
    assert_eq!(starts_of(&pass).await, starts(&[("their-on", false)]));
}

/// A start by itself gives what the operator chose, and names the desk that has
/// the record.
#[tokio::test]
async fn a_start_for_another_desk_asks_for_the_same_console() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["theirs"], 0);
    give_to_another_desk(dir.path(), &["theirs"], &[]);
    let text = std::fs::read_to_string(custody_file(dir.path())).expect("the record");
    let mut file: serde_json::Value = serde_json::from_str(&text).expect("it parses");
    file["consoles"][0]["checkout"] = "fix-it".into();
    file["consoles"][0]["name"] = "Reviewer".into();
    std::fs::write(custody_file(dir.path()), file.to_string()).expect("it is written");
    // The own desk cannot be read: this console does not need it.
    std::fs::write(dir.path().join("desk.toml"), "not a desk [").expect("a broken desk");
    let (pass, _stop) = pass_in(dir.path());
    let waiting = pass.waiting().await;
    let query = pass.query(waiting.first().expect("one console waits"));
    let asked = [&query.checkout, &query.name, &query.desk].map(Option::as_deref);
    assert_eq!(asked, [Some("fix-it"), Some("Reviewer"), Some(MAIN)]);
}

#[tokio::test]
async fn a_console_on_both_desks_is_always_on_when_one_of_them_says_so() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["both"], 0);
    give_to_another_desk(dir.path(), &["both"], &["both"]);
    save_desk(dir.path(), vec![agent("both", false, None)]);
    let (pass, _stop) = pass_in(dir.path());
    assert_eq!(starts_of(&pass).await, starts(&[("both", false)]));
}

/// The record is not on this daemon's own desk, so the check after the wait
/// must not look for it there.
#[tokio::test]
async fn a_console_of_another_desk_is_closed_only_when_no_record_keeps_it() {
    let dir = tempfile::tempdir().expect("a temp dir");
    save_custody(dir.path(), &["theirs"], 0);
    give_to_another_desk(dir.path(), &["theirs"], &[]);
    save_desk(dir.path(), vec![agent("gone", true, None)]);
    let (pass, _stop) = pass_in(dir.path());
    let closed = |id: &str| is_closed(&pass.host.sessions, RecordAt::OtherDesk, id.to_owned());
    assert_eq!(
        (closed("theirs").await, closed("gone").await),
        (false, true)
    );
}
