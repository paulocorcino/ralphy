use std::sync::Arc;
use std::time::{Duration, Instant};

use super::screens::screen_file;
use super::*;
use crate::session::screen::{Screen, SCROLLBACK_LINES};
use crate::session::{console_spec, SessionManager};

pub(super) fn store() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let ids = dir.path().join("daemon-session-id");
    (dir, ids)
}

fn custody_file(ids: &Path) -> PathBuf {
    ids.with_file_name("consoles").join("custody.json")
}

fn read_record(ids: &Path) -> File {
    let text = std::fs::read_to_string(custody_file(ids)).expect("the record exists");
    serde_json::from_str(&text).expect("the record parses")
}

pub(super) fn spawn(manager: &Arc<SessionManager>) -> SessionId {
    let spec = console_spec(std::env::temp_dir(), 24, 80, None);
    let (id, _att) = manager
        .spawn_attached(
            "owner/r".to_owned(),
            "claude".to_owned(),
            "console".to_owned(),
            None,
            None,
            Some("rec-1".to_owned()),
            spec,
        )
        .expect("the platform shell must spawn");
    id
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_custody_record_follows_spawn_and_end() {
    let (_dir, ids) = store();
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    let id = spawn(&manager);
    let sess = Arc::clone(&manager.sessions.lock().expect("sessions")[&id]);
    let pid = sess
        .session
        .lock()
        .expect("session")
        .root()
        .expect("a root")
        .pid;
    let entry = read_record(&ids).consoles.remove(0);
    assert_eq!(
        (entry.session, entry.record.as_deref()),
        (id, Some("rec-1"))
    );
    let root = entry.root.expect("the root is kept");
    assert_eq!(root.pid, pid);
    assert!(root.exe.is_some(), "the executable is kept");
    assert!(root.created.is_some(), "the creation time is kept");
    assert_eq!(root.created, ralphy_proc_util::pid::process_created(pid));
    assert!(!entry.ended);
    wait_for("the first output", || *sess.started.borrow());
    // The child ends by itself: the session is not closed by the operator.
    sess.session.lock().expect("session").close();
    drop(sess);
    wait_for("the end", || manager.list().is_empty());
    let entry = read_record(&ids).consoles.remove(0);
    assert!(entry.ended, "an end marks the entry ended");
    assert!(entry.screen, "an end keeps the last screen");
}

/// The child ends by itself after the stop request, as in a shutdown.
#[tokio::test(flavor = "multi_thread")]
async fn a_console_that_ends_during_a_stop_stays_active() {
    let (_dir, ids) = store();
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    let id = spawn(&manager);
    let sess = Arc::clone(&manager.sessions.lock().expect("sessions")[&id]);
    wait_for("the first output", || *sess.started.borrow());
    let (stop, _stopped) = tokio::sync::watch::channel(false);
    crate::serve::announce_stop(Some(&manager), &stop);
    sess.session.lock().expect("session").close();
    drop(sess);
    wait_for("the end", || manager.list().is_empty());
    let entry = read_record(&ids).consoles.remove(0);
    assert!(!entry.ended, "the stop ended it, not the operator");
    assert!(entry.screen, "its last screen is kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_a_console_forgets_its_custody_entry() {
    let (_dir, ids) = store();
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    let id = spawn(&manager);
    assert_eq!(read_record(&ids).consoles.len(), 1);
    assert!(manager.close(id));
    wait_for("the end", || manager.list().is_empty());
    assert!(
        read_record(&ids).consoles.is_empty(),
        "close removes the entry"
    );
}

#[test]
fn a_start_with_no_record_writes_none() {
    let (_dir, ids) = store();
    let _manager = SessionManager::continuing(ids.clone());
    assert!(!custody_file(&ids).exists(), "no console, no record");
}

#[test]
fn a_bad_custody_file_is_set_aside() {
    let (_dir, ids) = store();
    let file = custody_file(&ids);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("mkdir");
    std::fs::write(&file, b"{ not json").expect("write");
    let manager = SessionManager::continuing(ids.clone());
    assert!(manager.list().is_empty());
    let bad = std::fs::read(file.with_extension("json.bad")).expect("the bad file is kept");
    assert_eq!(bad, b"{ not json");
    assert!(
        read_record(&ids).consoles.is_empty(),
        "the record starts empty"
    );
}

/// A helper child this test starts: the test binary running [`a_child_that_waits`].
fn helper_child() -> std::process::Child {
    let mut cmd = std::process::Command::new(std::env::current_exe().expect("current_exe"));
    cmd.args([
        "--exact",
        "session::manager::custody::tests::a_child_that_waits",
    ]);
    cmd.env(HELPER_CHILD, "1");
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    ralphy_proc_util::own_process_group(&mut cmd);
    cmd.spawn().expect("spawn the test binary")
}

/// Set only in the helper child, so a plain run of [`a_child_that_waits`] returns.
const HELPER_CHILD: &str = "RALPHY_CUSTODY_HELPER_CHILD";

#[test]
fn a_child_that_waits() {
    if std::env::var_os(HELPER_CHILD).is_none() {
        return;
    }
    std::thread::sleep(Duration::from_secs(60));
}

pub(super) fn orphan(pid: u32, created: u64) -> Entry {
    Entry {
        record: Some("rec-1".to_owned()),
        desk: None,
        session: 7,
        repo: "owner/r".to_owned(),
        agent: "claude".to_owned(),
        kind: "agent".to_owned(),
        checkout: None,
        environment: None,
        root: Some(Root {
            pid,
            created: Some(created),
            exe: Some(PathBuf::from("helper.exe")),
        }),
        screen: false,
        ended: false,
        to_start: false,
        conversation: None,
        idle_minutes: None,
        shell: None,
    }
}

fn live_as(created: u64) -> impl Fn(u32) -> Option<Root> {
    move |pid| Some(orphan(pid, created).root.expect("a root"))
}

fn exited(child: &mut std::process::Child) -> bool {
    child.try_wait().expect("poll the child").is_some()
}

#[test]
fn a_matching_orphan_is_ended_at_start() {
    let mut child = helper_child();
    let mut entries = vec![orphan(child.id(), 42)];
    let ended = end_orphans(&mut entries, live_as(42));
    assert_eq!(
        ended.iter().map(|r| r.pid).collect::<Vec<_>>(),
        [child.id()]
    );
    wait_for("the orphan to end", || exited(&mut child));
    assert!(entries[0].ended);
}

#[test]
fn a_reused_pid_is_not_touched() {
    let mut child = helper_child();
    let mut entries = vec![orphan(child.id(), 42)];
    let ended = end_orphans(&mut entries, live_as(43));
    std::thread::sleep(Duration::from_millis(300));
    let alive = !exited(&mut child);
    child.kill().expect("end the helper child");
    child.wait().expect("reap the helper child");
    assert!(
        ended.is_empty() && alive,
        "a process with another creation time was ended"
    );
}

#[test]
fn a_root_matches_after_exec_only_on_unix() {
    let recorded = orphan(7, 42).root.expect("a root");
    let after_exec = Root {
        exe: Some(PathBuf::from("agent")),
        ..recorded.clone()
    };
    assert_eq!(recorded.matches(&after_exec), cfg!(unix));
    let unknown_time = Root {
        created: None,
        ..recorded.clone()
    };
    assert!(!unknown_time.matches(&unknown_time.clone()));
}

#[tokio::test(flavor = "multi_thread")]
async fn save_screens_writes_each_console_screen() {
    let (_dir, ids) = store();
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    spawn(&manager);
    manager.save_screens();
    let screen = custody_file(&ids).with_file_name("rec-1.screen");
    assert!(screen.is_file(), "the screen file is written");
    assert!(
        read_record(&ids).consoles[0].screen,
        "the entry says it has a screen"
    );
}

#[test]
fn a_saved_screen_reads_back_as_its_text() {
    let (_dir, ids) = store();
    let custody = Custody::load(custody_file(&ids));
    custody.entries().push(orphan(1, 42));
    let mut screen = Screen::new(6, 20, SCROLLBACK_LINES);
    screen.feed(b"hello\r\n\x1b[31mred\x1b[0m line\r\nlast");
    let text = screen.text();
    custody.save_screens(&[(7, "rec-1".to_owned(), screen_file(&mut screen))]);
    assert_eq!(
        custody.saved_screen_text("rec-1").as_deref(),
        Some(text.as_str())
    );
}

#[test]
fn forgetting_an_entry_deletes_its_screen() {
    let (_dir, ids) = store();
    let custody = Custody::load(custody_file(&ids));
    custody.entries().push(orphan(1, 42));
    let mut screen = Screen::new(6, 20, SCROLLBACK_LINES);
    custody.save_screens(&[(7, "rec-1".to_owned(), screen_file(&mut screen))]);
    let file = custody_file(&ids).with_file_name("rec-1.screen");
    assert!(file.is_file());
    custody.forget(7);
    assert!(!file.exists(), "the screen file is deleted with its entry");
}

#[test]
fn a_live_daemon_keeps_its_consoles_from_a_second_start() {
    let (_dir, ids) = store();
    let mut daemon = helper_child();
    let mut root = helper_child();
    let file = File {
        unsettled_starts: 0,
        version: VERSION,
        daemon: Some(Writer {
            pid: daemon.id(),
            created: 42,
        }),
        boot: ralphy_proc_util::pid::boot_id(),
        consoles: vec![orphan(root.id(), 42)],
    };
    let path = custody_file(&ids);
    write_file(&path, &file).expect("write the record");
    let before = std::fs::read(&path).expect("read the record");
    Custody::load(path.clone()).end_orphans_at_start(live_as(42));
    std::thread::sleep(Duration::from_millis(300));
    let alive = !exited(&mut root);
    for child in [&mut daemon, &mut root] {
        child.kill().expect("end the helper child");
        child.wait().expect("reap the helper child");
    }
    assert!(alive, "a console of a live daemon was ended");
    assert_eq!(std::fs::read(&path).expect("read the record"), before);
}

/// An inactive console keeps its conversation over a daemon start; an entry
/// with no desk record has no window that could continue it.
#[test]
fn the_start_pass_keeps_each_console_with_a_desk_record() {
    let (_dir, ids) = store();
    let mut unnamed = orphan(1, 42);
    unnamed.record = None;
    let mut named = orphan(2, 42);
    named.conversation = Some(talk("c1", true));
    let path = custody_file(&ids);
    let file = File {
        unsettled_starts: 0,
        version: VERSION,
        daemon: None,
        boot: None,
        consoles: vec![unnamed, named],
    };
    write_file(&path, &file).expect("write the record");
    Custody::load(path).end_orphans_at_start(|_| None);
    let mut kept = read_record(&ids).consoles;
    assert_eq!(kept.len(), 1, "only the named entry stays");
    let kept = kept.remove(0);
    assert!(kept.ended);
    assert_eq!(kept.conversation, Some(talk("c1", true)));
}

fn talk(id: &str, can_continue: bool) -> Conversation {
    Conversation {
        id: id.to_owned(),
        can_continue,
        scheduled: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_launch_takes_the_entry_of_its_desk_record() {
    let (_dir, ids) = store();
    let manager = Arc::new(SessionManager::continuing(ids.clone()));
    manager.custody.entries().push(orphan(1, 42));
    let id = spawn(&manager);
    let entries = read_record(&ids).consoles;
    assert_eq!(
        entries.iter().map(|e| e.session).collect::<Vec<_>>(),
        [id],
        "one entry per desk record"
    );
}

pub(super) fn desk_with(ids: &Path, records: &[&str]) -> PathBuf {
    let window = |id: &&str| {
        serde_json::json!({
            "id": id, "kind": "agent", "repo": "owner/r", "agent": "claude",
            "rect": { "left": 0, "top": 0, "width": 100, "height": 100 },
        })
    };
    let windows: Vec<_> = records.iter().map(window).collect();
    let desk = serde_json::from_value(serde_json::json!({ "windows": windows, "fences": [] }))
        .expect("a desk");
    let path = ids.with_file_name("desk.toml");
    crate::desk::save_to(&desk, &path).expect("write the desk");
    path
}

#[test]
fn a_start_keeps_only_the_inactive_consoles_of_the_desk() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids.clone());
    let ended = |record: &str| Entry {
        record: Some(record.to_owned()),
        ended: true,
        ..orphan(1, 42)
    };
    let mut running = ended("rec-run");
    running.ended = false;
    *manager.custody.entries() = vec![ended("rec-1"), ended("rec-gone"), running];
    manager.keep_consoles_of(&desk_with(&ids, &["rec-1"]));
    let kept: Vec<_> = read_record(&ids)
        .consoles
        .into_iter()
        .filter_map(|e| e.record)
        .collect();
    assert_eq!(kept, ["rec-1", "rec-run"]);
}

#[test]
fn an_unreadable_desk_removes_no_console() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids.clone());
    let mut inactive = orphan(1, 42);
    inactive.ended = true;
    manager.custody.entries().push(inactive);
    let desk = ids.with_file_name("desk.toml");
    std::fs::write(&desk, "not = [toml").expect("write");
    manager.keep_consoles_of(&desk);
    assert_eq!(manager.custody.entries().len(), 1);
}

#[test]
fn a_record_of_another_boot_ends_nothing_and_keeps_its_consoles() {
    let (_dir, ids) = store();
    let mut root = helper_child();
    let file = File {
        unsettled_starts: 0,
        version: VERSION,
        daemon: None,
        boot: Some("an earlier boot".to_owned()),
        consoles: vec![orphan(root.id(), 42)],
    };
    write_file(&custody_file(&ids), &file).expect("write the record");
    Custody::load(custody_file(&ids)).end_orphans_at_start(live_as(42));
    std::thread::sleep(Duration::from_millis(300));
    let alive = !exited(&mut root);
    root.kill().expect("end the helper child");
    root.wait().expect("reap the helper child");
    assert!(
        alive,
        "a process of this boot was taken for an orphan of another"
    );
    let consoles = read_record(&ids).consoles;
    assert!(consoles.len() == 1 && consoles[0].ended);
}

#[test]
fn only_a_conversation_that_can_continue_in_its_checkout_is_continued() {
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids);
    let with = |record: &str, conversation| Entry {
        record: Some(record.to_owned()),
        conversation,
        ..orphan(1, 42)
    };
    *manager.custody.entries() = vec![
        with("rec-yes", Some(talk("c1", true))),
        with("rec-launched", Some(talk("c2", false))),
        with("rec-none", None),
        Entry {
            checkout: Some("wt".to_owned()),
            ..with("rec-tree", Some(talk("c3", true)))
        },
    ];
    let continued = ["rec-yes", "rec-launched", "rec-none", "rec-unknown"]
        .map(|record| manager.conversation_to_continue(record, None));
    assert_eq!(continued, [Some("c1".to_owned()), None, None, None]);
    let in_tree = [Some("wt"), None].map(|c| manager.conversation_to_continue("rec-tree", c));
    assert_eq!(
        in_tree,
        [Some("c3".to_owned()), None],
        "a new checkout starts new"
    );
}

/// Continue only when the conversation and the agent can continue and the
/// folder is there; Start new otherwise (ADR-0083 D21).
#[test]
fn the_main_action_continues_only_what_can_continue_in_its_folder() {
    use crate::session::MainAction::{Continue, StartNew};
    let (_dir, ids) = store();
    let manager = SessionManager::continuing(ids);
    let entry = |record: &str, agent: &str, can_continue: bool| Entry {
        record: Some(record.to_owned()),
        agent: agent.to_owned(),
        conversation: Some(talk("c1", can_continue)),
        ..orphan(1, 42)
    };
    *manager.custody.entries() = vec![
        entry("rec-yes", "claude", true),
        entry("rec-launched", "claude", false),
        entry("rec-copilot", "copilot", true),
    ];
    let there = |record: &str| manager.main_action(record, |_, _| true);
    assert_eq!(there("rec-yes"), Continue);
    for record in ["rec-launched", "rec-copilot", "rec-unknown"] {
        assert_eq!(there(record), StartNew, "{record}");
    }
    assert_eq!(manager.main_action("rec-yes", |_, _| false), StartNew);
}
