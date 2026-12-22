use super::kept::{push_capped, SCROLLBACK_CAP_BYTES};
use super::*;
use crate::session::console_spec;
use crate::session::screen::Screen;

mod agent_state;
mod attempt;
mod deactivate;
mod replay;
mod resume;
mod start_notice;
#[cfg(windows)]
mod unattended;

/// Attaches while a pump publishes `chunks`, with one attach in the middle
/// for certain: the pump publishes the first half, waits until the test
/// thread made one attach, then publishes the rest while the test thread
/// attaches again, at most `most` times. Returns the middle attach and the
/// later ones.
fn attach_during_a_pump(
    kept: &Arc<Mutex<KeptOutput>>,
    tx: &broadcast::Sender<Arc<[u8]>>,
    chunks: Vec<Vec<u8>>,
    most: usize,
    attach: impl Fn() -> Subscribed,
) -> (Subscribed, Vec<Subscribed>) {
    let (half_tx, half_rx) = std::sync::mpsc::channel();
    let (attached_tx, attached_rx) = std::sync::mpsc::channel();
    let pump = std::thread::spawn({
        let (kept, tx) = (Arc::clone(kept), tx.clone());
        move || {
            let half = chunks.len() / 2;
            let mut chunks = chunks.into_iter();
            for chunk in chunks.by_ref().take(half) {
                publish(&kept, &tx, chunk);
            }
            half_tx
                .send(())
                .expect("the test thread waits for the half");
            attached_rx
                .recv()
                .expect("the test thread says when it attached");
            for chunk in chunks {
                publish(&kept, &tx, chunk);
            }
        }
    });
    half_rx
        .recv()
        .expect("the pump says when half is published");
    let middle = attach();
    attached_tx.send(()).expect("the pump waits for the attach");
    let mut later = Vec::new();
    while !pump.is_finished() && later.len() < most {
        later.push(attach());
    }
    pump.join().expect("the pump thread does not panic");
    (middle, later)
}

#[test]
fn scrollback_ring_is_bounded() {
    let mut ring = std::collections::VecDeque::new();
    // Fed in ≥2 chunks: proves the cap holds across successive pushes, not
    // only on a single oversized write.
    push_capped(&mut ring, b"012345", 8);
    push_capped(&mut ring, b"6789AB", 8);
    assert_eq!(ring.len(), 8, "ring must not exceed the cap");
    assert_eq!(
        ring.iter().copied().collect::<Vec<u8>>(),
        b"456789AB".to_vec(),
        "the FRONT is dropped and the tail retained"
    );
}

/// The replay of a reattach is the ring; a cap of 256 KiB gave 407 of 600
/// measured reattaches a full ring (#689).
#[test]
fn scrollback_cap_is_512_kib() {
    assert_eq!(SCROLLBACK_CAP_BYTES, 512 * 1024);
}

/// The writer slot and the watcher list are separate registers: a watcher may
/// never make the slot LOOK occupied (which would refuse an honest attach with
/// `409`), and it must be reachable while the slot IS held (which is the whole
/// point — a second workbench sees the session instead of stealing it).
///
/// Spawns the platform shell rather than the helper child bin: `CARGO_BIN_EXE_*`
/// is visible only to integration tests (docs/TESTING.md → What may be faked), and
/// nothing here talks to the child — the session only has to be LIVE.
#[tokio::test]
async fn a_watcher_does_not_occupy_the_writer_slot() {
    let manager = Arc::new(SessionManager::new());
    let spec = console_spec(std::env::temp_dir(), 24, 80, None);
    let (id, writer) = manager
        .spawn_attached(
            "~".to_owned(),
            "console".to_owned(),
            "console".to_owned(),
            None,
            None,
            None,
            spec,
        )
        .expect("the platform shell must spawn — the free console depends on it");
    drop(writer); // the slot is free; only the watcher list is about to fill

    let watcher = manager
        .watch(id, None)
        .expect("a live session is always watchable");
    assert!(!watcher.writer, "watch() yields a reader, never the baton");
    let taker = manager
        .attach(id, false)
        .expect("a registered watcher must not make the writer slot look busy");
    assert!(taker.writer, "a plain attach takes the baton");
    let second = manager
        .watch(id, None)
        .expect("a BUSY session is still watchable — watch never refuses with Busy");
    assert!(!second.writer);

    // A departing watcher deregisters EXACTLY its own token: drop the first
    // and the second must still be told the session ended. Inverting the
    // guard's `ptr_eq` (keep the departing one, drop everyone else) makes
    // this reason `None`.
    let survivor = Arc::clone(&second.evict);
    drop(watcher);
    manager.close(id);
    assert_eq!(
        survivor.reason(),
        Some(EndReason::ChildExited),
        "a watcher that outlives another must still receive the end signal"
    );
    assert_eq!(
        taker.evict.reason(),
        Some(EndReason::ChildExited),
        "…and so must the writer"
    );
}

/// ADR-0059 §6 through the listing, not the pure `render`: a `working`
/// observed longer than `STALE_AFTER` ago lists as `unknown`, a fresh one
/// as `working`, a `waiting` never ages — and `list` reads the observation
/// the tick stored, so replacing the render with a bare clone would red.
/// A console before its first hook line lists no state at all.
#[tokio::test]
async fn list_renders_the_agent_state_with_the_staleness_rule() {
    use crate::agent_state::STALE_AFTER;
    use std::io::Write;
    let manager = Arc::new(SessionManager::new());
    let dir = tempfile::tempdir().expect("temp dir");
    let files = crate::agent_state::StatusFiles::for_session(dir.path(), 1);
    let status = files.status.clone();
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.status = Some(files);
    let (id, _att) = manager
        .spawn_attached(
            "owner/r".to_owned(),
            "claude".to_owned(),
            "agent".to_owned(),
            None,
            None,
            None,
            spec,
        )
        .expect("the platform shell must spawn");
    let sess = Arc::clone(&manager.sessions.lock().expect("sessions mutex")[&id]);
    let now = SystemTime::now();
    assert_eq!(
        manager.list_at(now)[0].agent_state,
        None,
        "no hook fired, no state"
    );
    // The line is read at `seen`, so the observation is that old at `now`.
    let observe = |event: &str, seen: SystemTime| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&status)
            .expect("open the status file");
        writeln!(
            file,
            r#"{{"event":"{event}","tool_name":"Bash","tool_input":null,"ts":"t"}}"#
        )
        .expect("append the status line");
        sess.poll_status(seen, None);
    };
    let state_at = |now: SystemTime| {
        manager.list_at(now)[0]
            .agent_state
            .as_ref()
            .and_then(|a| a.state.clone())
    };
    let seen = now - STALE_AFTER - std::time::Duration::from_secs(60);
    observe("UserPromptSubmit", seen);
    assert_eq!(
        state_at(seen + STALE_AFTER - std::time::Duration::from_secs(60)),
        Some("working".to_owned())
    );
    assert_eq!(state_at(now), Some("unknown".to_owned()));
    assert_eq!(
        manager
            .get(id)
            .and_then(|i| i.agent_state)
            .and_then(|a| a.state),
        Some("unknown".to_owned()),
        "`get` renders too"
    );
    observe("PermissionRequest", seen);
    assert_eq!(
        state_at(now),
        Some("waiting".to_owned()),
        "a question never goes stale"
    );
    manager.close(id);
}

/// `console_in` is the (repo, checkout) pair, exactly: another repo's
/// console in a same-named worktree, or this repo's console in the primary
/// (`checkout: None`), never gates a remove. Spawns the platform shell for
/// the same reason as the watcher test above.
#[tokio::test]
async fn console_in_matches_only_the_repo_and_checkout_pair() {
    let manager = Arc::new(SessionManager::new());
    let spawn = |repo: &str, checkout: Option<&str>| {
        manager
            .spawn_attached(
                repo.to_owned(),
                "claude".to_owned(),
                "agent".to_owned(),
                None,
                checkout.map(str::to_owned),
                None,
                console_spec(std::env::temp_dir(), 24, 80, None),
            )
            .expect("the platform shell must spawn")
    };
    assert!(!manager.console_in("owner/r", "wt-a"), "empty table");
    let (in_wt, _w1) = spawn("owner/r", Some("wt-a"));
    let (_primary, _w2) = spawn("owner/r", None);
    let (_other, _w3) = spawn("owner/other", Some("wt-a"));
    assert!(manager.console_in("owner/r", "wt-a"));
    assert!(
        !manager.console_in("owner/r", "wt-b"),
        "a different worktree"
    );
    assert!(
        !manager.console_in("owner/x", "wt-a"),
        "a same-named worktree of another repo"
    );
    manager.close(in_wt);
    assert!(
        !manager.console_in("owner/r", "wt-a"),
        "closed: the primary's console (checkout None) is not a match"
    );
    for id in manager.list().iter().map(|s| s.id) {
        manager.close(id);
    }
}

/// A restarted daemon must not re-issue an id the last one used: a browser
/// still holding `?id=N` would otherwise reattach to whichever NEW session drew
/// N. A manager over the same record continues past it; a first boot starts at 1.
#[test]
fn a_manager_over_the_same_record_continues_past_the_last_id() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let file = dir.path().join("daemon-session-id");

    let first = SessionManager::continuing(file.clone());
    assert_eq!(first.reserve_id(), 1, "a first boot starts at 1");
    assert_eq!(first.reserve_id(), 2);
    drop(first);

    let restarted = SessionManager::continuing(file.clone());
    assert_eq!(
        restarted.reserve_id(),
        3,
        "a restart continues past the record"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("the record").trim(),
        "3"
    );
}

/// A corrupt record restarts the sequence rather than refusing sessions.
#[test]
fn a_corrupt_record_restarts_at_one() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let file = dir.path().join("daemon-session-id");
    std::fs::write(&file, "not a number").expect("seeding the record");
    assert_eq!(SessionManager::continuing(file).reserve_id(), 1);
}

/// A panic in one thread that holds the session table must not make every
/// later console call panic: the table is still read and changed.
#[test]
fn a_panic_under_the_sessions_lock_leaves_the_table_usable() {
    let manager = Arc::new(SessionManager::new());
    let poisoner = Arc::clone(&manager);
    let joined = std::thread::spawn(move || {
        let _held = poisoner.sessions.lock();
        panic!("a panic while the session table is held");
    })
    .join();
    assert!(joined.is_err() && manager.sessions.is_poisoned());
    assert!(manager.list().is_empty());
    assert!(manager.get(7).is_none());
    assert!(!manager.close(7));
}
