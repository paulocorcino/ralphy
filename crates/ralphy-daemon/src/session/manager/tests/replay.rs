use super::*;
use crate::session::manager::kept::between_replay_and_subscribe;

/// A cursor-up redraw is right only at the width it was written at (#689).
/// Output written at 120 columns, then a resize to 60, then more output: the
/// replay, written into a new 60-column screen, gives the session's own
/// screen. The raw bytes would put the redraw in the wrong place.
#[test]
fn a_replay_rebuilds_the_screen_after_a_width_change() {
    let mut kept = KeptOutput::new(1, 24, 120);
    let mut wide = Vec::new();
    for i in 0..40 {
        let line = format!(
            "\x1b[3{}mline {i:03} {}\x1b[0m\r\n",
            i % 7 + 1,
            "x".repeat(100)
        );
        wide.extend_from_slice(line.as_bytes());
    }
    wide.extend_from_slice(b"\x1b[3A\x1b[100Cdone\r\n\r\n\r\n");
    kept.push(&wide);
    kept.resize(24, 60);
    kept.push(b"narrow after the resize\r\n");

    let mut fresh = Screen::new(24, 60, screen::SCROLLBACK_LINES);
    fresh.feed(&kept.replay(None).0);
    let session = kept.screen.as_ref().expect("no panic was caught").text();
    assert!(session.contains("done"), "the redraw is on the screen");
    assert_eq!(fresh.text(), session);
}

/// EXACTLY-ONCE REPLAY INVARIANT at the seam: a pump publishes numbered
/// lines while attaches happen on another thread. Every attach sees each line
/// exactly once, in its replay or on its live receiver. The pump waits for
/// one attach in the middle, so the test does not depend on the scheduler.
#[test]
fn every_line_is_in_the_replay_or_on_the_live_receiver_once() {
    const LINES: usize = 800;
    let line = |i: usize| format!("L{i:04} {}", "-".repeat(70));
    let kept = Arc::new(Mutex::new(KeptOutput::new(1, 24, 80)));
    let (tx, _) = broadcast::channel(BROADCAST_CAP);
    let chunks = (0..LINES)
        .map(|i| format!("{}\r\n", line(i)).into_bytes())
        .collect();
    // Each attach is checked below, and a check costs a screen; 100 attaches
    // keep the test short.
    let (middle, later) = attach_during_a_pump(&kept, &tx, chunks, 100, || {
        replay_and_subscribe(&kept, &tx, None)
    });

    let replayed = |replay: &[u8]| -> Vec<String> {
        let mut screen = Screen::new(24, 80, screen::SCROLLBACK_LINES);
        screen.feed(replay);
        screen
            .text()
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let expected: Vec<String> = (0..LINES).map(line).collect();
    assert_eq!(
        replayed(&middle.replay),
        expected[..LINES / 2],
        "the middle attach replays the first half"
    );
    for (n, mut sub) in std::iter::once(middle).chain(later).enumerate() {
        let mut seen = replayed(&sub.replay);
        while let Ok(chunk) = sub.rx.try_recv() {
            let text = String::from_utf8(chunk.to_vec()).expect("the test writes ASCII");
            seen.extend(text.lines().map(str::to_owned));
        }
        assert_eq!(seen, expected, "attach {n}");
    }
}

/// EXACTLY-ONCE REPLAY INVARIANT with no second thread: a publish tried
/// after an attach took its replay, and before it subscribed, must wait for
/// the lock. Then it reaches the live receiver, and the attach sees it once.
#[test]
fn a_publish_between_the_replay_and_the_subscribe_waits_for_the_lock() {
    let kept = Arc::new(Mutex::new(KeptOutput::new(1, 24, 80)));
    let (tx, _) = broadcast::channel(BROADCAST_CAP);
    publish(&kept, &tx, b"before\r\n".to_vec());
    let waited = std::rc::Rc::new(std::cell::Cell::new(false));
    between_replay_and_subscribe::set({
        let (kept, tx, waited) = (Arc::clone(&kept), tx.clone(), std::rc::Rc::clone(&waited));
        // A publish takes the lock; a busy lock makes it wait.
        move || match kept.try_lock() {
            Ok(free) => {
                drop(free);
                publish(&kept, &tx, b"between\r\n".to_vec());
            }
            Err(_) => waited.set(true),
        }
    });
    let mut sub = replay_and_subscribe(&kept, &tx, Some(0));
    if waited.get() {
        publish(&kept, &tx, b"between\r\n".to_vec());
    }
    assert_eq!(
        sub.offset,
        u64::try_from(sub.replay.len()).expect("a length fits u64")
    );
    let mut seen = sub.replay;
    while let Ok(chunk) = sub.rx.try_recv() {
        seen.extend_from_slice(&chunk);
    }
    assert_eq!(seen, b"before\r\nbetween\r\n");
}

/// An overflow leaves exactly the last `cap` bytes, in order, across chunks.
#[test]
fn the_ring_keeps_the_last_cap_bytes_after_overflow() {
    let cap = 4096;
    let all: Vec<u8> = (0..cap + 1000)
        .map(|n| u8::try_from(n % 251).expect("below 251"))
        .collect();
    let mut ring = std::collections::VecDeque::new();
    for chunk in [&all[..700], &all[700..3000], &all[3000..]] {
        push_capped(&mut ring, chunk, cap);
    }
    assert_eq!(
        ring.iter().copied().collect::<Vec<u8>>(),
        all[all.len() - cap..]
    );
}

/// Every receiver of a chunk gets the same buffer, not a copy.
#[test]
fn every_watcher_of_a_chunk_gets_the_same_buffer() {
    let kept = Arc::new(Mutex::new(KeptOutput::new(1, 24, 80)));
    let (tx, _) = broadcast::channel(BROADCAST_CAP);
    let mut first = replay_and_subscribe(&kept, &tx, None);
    let mut second = replay_and_subscribe(&kept, &tx, None);
    publish(&kept, &tx, b"shared\r\n".to_vec());
    let one = first
        .rx
        .try_recv()
        .expect("the first watcher got the chunk");
    let two = second.rx.try_recv().expect("the second watcher got it");
    assert!(Arc::ptr_eq(&one, &two));
    assert_eq!(&*one, b"shared\r\n");
}

/// The writer and a watcher get the same replay: the screen snapshot.
#[tokio::test]
async fn a_watcher_gets_the_same_replay_as_the_writer() {
    let manager = Arc::new(SessionManager::new());
    let (id, writer) = manager
        .spawn_attached(
            "~".to_owned(),
            "console".to_owned(),
            "console".to_owned(),
            None,
            None,
            None,
            console_spec(std::env::temp_dir(), 24, 80, None),
        )
        .expect("the platform shell must spawn");
    writer
        .write(b"echo ralphy\r")
        .expect("the shell takes input");
    drop(writer);
    // The shell may still be writing; two attaches are equal once it stops.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let writer = manager.attach(id, true).expect("a live session");
        let watcher = manager.watch(id, None).expect("a live session");
        if !writer.snapshot.is_empty() && writer.snapshot == watcher.snapshot {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the writer's and the watcher's replays never matched"
        );
        drop((writer, watcher));
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    manager.close(id);
}

/// A panic in the emulator breaks the screen, and every later replay is the
/// raw ring (ADR-0079 D3). The ring keeps every byte, also the ones before
/// the panic.
#[test]
fn a_broken_screen_falls_back_to_the_raw_ring() {
    let mut kept = KeptOutput::new(1, 24, 80);
    kept.push(b"before\r\n");
    assert_ne!(
        kept.replay(None).0,
        b"before\r\n",
        "a working screen replays a snapshot"
    );
    assert!(kept.on_screen(|_| panic!("a test panic")).is_none());
    kept.push(b"after\r\n");
    assert!(kept.screen.is_none(), "the screen stays broken");
    assert_eq!(kept.replay(None).0, b"before\r\nafter\r\n");
}

/// The memory budget of ADR-0079 D4 is for screens that keep
/// `SCROLLBACK_LINES` lines: 30 sessions at 200 columns, each fed 512 KiB of
/// the harness's flood pattern, keep at most that many lines above their
/// visible rows, and a ring of at most 512 KiB.
#[test]
fn thirty_full_sessions_keep_only_the_scrollback_lines() {
    const ROWS: u16 = 50;
    let mut flood = Vec::new();
    let mut n = 0usize;
    while flood.len() < 512 * 1024 {
        n += 1;
        let line = |k: usize| {
            format!(
                "\x1b[3{}m{:<70}\x1b[0m\r\n",
                k % 7 + 1,
                format!("LINE {k} ")
            )
        };
        flood.extend_from_slice(line(n).as_bytes());
        if n.is_multiple_of(20) {
            flood.extend_from_slice(b"\x1b[3A");
            for again in n - 2..=n {
                flood.extend_from_slice(line(again).as_bytes());
            }
        }
    }
    for session in 0..30 {
        let mut kept = KeptOutput::new(session, ROWS, 200);
        for chunk in flood.chunks(8192) {
            kept.push(chunk);
        }
        let lines = kept
            .screen
            .as_ref()
            .expect("no panic")
            .text()
            .lines()
            .count();
        assert!(
            lines <= screen::SCROLLBACK_LINES + usize::from(ROWS),
            "session {session} keeps {lines} lines"
        );
        assert!(kept.ring.len() <= SCROLLBACK_CAP_BYTES);
    }
}

/// A resize reaches the PTY and the screen with the same clamped size
/// (ADR-0079 D3), so a replay is written at the session size.
#[tokio::test]
async fn a_resize_gives_the_screen_the_clamped_session_size() {
    let manager = Arc::new(SessionManager::new());
    let (id, writer) = manager
        .spawn_attached(
            "~".to_owned(),
            "console".to_owned(),
            "console".to_owned(),
            None,
            None,
            None,
            console_spec(std::env::temp_dir(), 24, 80, None),
        )
        .expect("the platform shell must spawn");
    let sess = Arc::clone(&manager.sessions.lock().expect("sessions mutex")[&id]);
    let size = || {
        sess.kept
            .lock()
            .expect("kept output mutex")
            .screen
            .as_ref()
            .expect("no panic was caught")
            .size()
    };
    assert_eq!(size(), (24, 80), "the screen starts at the spawn size");
    writer.resize(30, 100).expect("the PTY takes a resize");
    assert_eq!(size(), (30, 100));
    writer
        .resize(1000, 1)
        .expect("the PTY takes a clamped resize");
    assert_eq!(size(), (300, 2));
    manager.close(id);
}

/// The session size goes to every attachment (ADR-0079 D6): a new one holds
/// the size now, a resize by the writer reaches a watcher, a resize to the
/// same size and a watcher's resize reach nobody, and the size outlives a
/// broken screen.
#[tokio::test]
async fn a_resize_by_the_writer_reaches_every_attachment() {
    let manager = Arc::new(SessionManager::new());
    let (id, writer) = manager
        .spawn_attached(
            "~".to_owned(),
            "console".to_owned(),
            "console".to_owned(),
            None,
            None,
            None,
            console_spec(std::env::temp_dir(), 24, 80, None),
        )
        .expect("the platform shell must spawn");
    let mut watcher = manager
        .watch(id, None)
        .expect("a live session is watchable");
    assert_eq!(*watcher.size.borrow_and_update(), (24, 80));

    watcher
        .resize(40, 120)
        .expect("a watcher's resize is dropped");
    assert!(
        !watcher.size.has_changed().expect("the session is live"),
        "a watcher does not size the session"
    );

    writer.resize(30, 100).expect("the PTY takes a resize");
    assert!(watcher.size.has_changed().expect("the session is live"));
    assert_eq!(*watcher.size.borrow_and_update(), (30, 100));
    writer.resize(30, 100).expect("the PTY takes a resize");
    assert!(
        !watcher.size.has_changed().expect("the session is live"),
        "the same size is not sent again"
    );

    let sess = Arc::clone(&manager.sessions.lock().expect("sessions mutex")[&id]);
    let mut kept = sess.kept.lock().expect("kept output mutex");
    assert!(kept.on_screen(|_| panic!("a test panic")).is_none());
    drop(kept);
    writer
        .resize(1000, 1)
        .expect("the PTY takes a clamped resize");
    assert_eq!(*watcher.size.borrow_and_update(), (300, 2));
    let late = manager
        .watch(id, None)
        .expect("a live session is watchable");
    assert_eq!(*late.size.borrow(), (300, 2));
    manager.close(id);
}
