//! A pass of the idle-time trigger over a live console.

use std::path::{Path, PathBuf};

use super::*;
use crate::agent_state::StatusFiles;
use crate::session::{
    console_spec, AskFirst, Attachment, DeactivateError, Deactivation, LaunchConversation,
};

const MINUTE: Duration = Duration::from_secs(60);
pub(crate) const STOP: &str = r#"{"event":"Stop","session_id":"c1","ts":"t"}"#;

/// The one agent console of a daemon, and the file of its hook lines.
pub(crate) struct Console {
    pub(crate) manager: Arc<SessionManager>,
    pub(crate) id: SessionId,
    pub(crate) attachment: Attachment,
    status: PathBuf,
}

impl Console {
    /// Append the hook line `line`, and wait until the console offers `offer`.
    pub(crate) async fn hook(&self, line: &str, offer: &[AskFirst]) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.status)
            .expect("the status file opens");
        writeln!(file, "{line}").expect("the hook line is written");
        let want = Some(Deactivation::Ready {
            ask: offer.to_vec(),
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.manager.get(self.id).and_then(|i| i.deactivation) != want {
            assert!(Instant::now() < deadline, "the hook line {line} never came");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    pub(crate) fn runs(&self) -> bool {
        self.manager.get(self.id).is_some()
    }

    fn plan(&self) -> Option<AutomaticSleep> {
        self.manager.get(self.id)?.automatic_sleep
    }

    fn follow(&self, on: bool, minutes: u32) {
        let setting = Setting::new(on, minutes).expect("a valid time");
        self.manager.auto_sleep().follow(setting, &self.manager);
    }
}

/// A console of the record `rec-1` on the platform shell, which continues the
/// conversation `c1`.
fn start(manager: &Arc<SessionManager>, dir: &Path, n: u64) -> Console {
    let files = StatusFiles::for_session(dir, n);
    let status = files.status.clone();
    let mut spec = console_spec(std::env::temp_dir(), 24, 80, None);
    spec.status = Some(files);
    spec.conversation = Some(LaunchConversation {
        id: "c1".to_owned(),
        continued: true,
    });
    let (id, attachment) = manager
        .spawn_attached(
            "owner/r".to_owned(),
            "claude".to_owned(),
            "agent".to_owned(),
            None,
            None,
            Some("rec-1".to_owned()),
            spec,
        )
        .expect("the platform shell must spawn");
    Console {
        manager: Arc::clone(manager),
        id,
        attachment,
        status,
    }
}

/// A console that finished a turn, under a trigger of 10 minutes.
async fn idle_console(dir: &Path) -> Console {
    let console = finished_console(dir).await;
    console.follow(true, 10);
    console
}

/// A console that finished a turn; the trigger was never on.
pub(crate) async fn finished_console(dir: &Path) -> Console {
    let manager = Arc::new(SessionManager::continuing(dir.join("daemon-session-id")));
    let console = start(&manager, dir, 1);
    console.hook(STOP, &[]).await;
    console
}

fn nothing_holds() -> Look {
    Look {
        always_on: BTreeSet::new(),
        open_requests: HashSet::new(),
    }
}

/// `n` passes, a minute apart, with these Always on records and open requests.
async fn passes(manager: &Arc<SessionManager>, n: u32, always_on: &[&str], open: &[SessionId]) {
    for _ in 0..n {
        pass(manager, MINUTE, || async {
            Some(Look {
                always_on: always_on.iter().map(|r| (*r).to_owned()).collect(),
                open_requests: open.iter().copied().collect(),
            })
        })
        .await;
    }
}

/// `n` passes with nothing that holds a console.
async fn free_passes(console: &Console, n: u32) {
    passes(&console.manager, n, &[], &[]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_console_with_no_use_for_the_idle_time_is_deactivated() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    // The first pass starts the clock.
    free_passes(&console, 10).await;
    let Some(AutomaticSleep::At(at)) = console.plan() else {
        panic!("a time is planned, not {:?}", console.plan());
    };
    let left = at.saturating_sub(now());
    assert!(
        (50..=60).contains(&left),
        "one minute is left, not {left} s"
    );
    assert_eq!(console.manager.idle_end("rec-1"), None);

    free_passes(&console, 1).await;
    assert!(!console.runs(), "its idle time ended");
    assert_eq!(console.manager.idle_end("rec-1"), Some(10));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_console_stays_and_starts_again_after_the_operator_acts() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    passes(&console.manager, 12, &["rec-1"], &[]).await;
    let always_on = AutomaticSleep::Held(IdleBlocker::AlwaysOn);
    assert_eq!(console.plan(), Some(always_on));
    // The desk of another daemon has the console, and says the same.
    let (other, record) = ("01ARZ3NDEKTSV4RRFFQ69G5FAV", "rec-1".to_owned());
    let records = BTreeSet::from([record]);
    console.manager.record_desk(console.id, other, None);
    let say = |on: &BTreeSet<String>| console.manager.keep_of_desk(other, &records, Some(on));
    say(&records);
    free_passes(&console, 12).await;
    assert_eq!(console.plan(), Some(always_on));
    say(&BTreeSet::new());
    passes(&console.manager, 12, &[], &[console.id]).await;
    let request = AutomaticSleep::Held(IdleBlocker::OpenRequest);
    assert_eq!(console.plan(), Some(request));
    free_passes(&console, 10).await;
    assert!(console.runs(), "the clock started again");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_turn_and_an_input_start_the_clock_again() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    free_passes(&console, 10).await;
    let prompt = r#"{"event":"UserPromptSubmit","session_id":"c1","ts":"t"}"#;
    console.hook(prompt, &[AskFirst::Working]).await;
    let failed = r#"{"event":"StopFailure","session_id":"c1","ts":"t"}"#;
    console.hook(failed, &[]).await;
    free_passes(&console, 10).await;
    assert!(console.runs(), "a turn ended");

    console.attachment.write(b"\x1b[A").expect("a key");
    free_passes(&console, 10).await;
    assert!(console.runs(), "a key was pressed");
    free_passes(&console, 1).await;
    assert!(!console.runs());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scheduled_task_holds_the_console_also_after_it_continues() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    let scheduled = r#"{"event":"Stop","session_id":"c1","ts":"t","scheduled":1}"#;
    console.hook(scheduled, &[AskFirst::ScheduledTasks]).await;
    free_passes(&console, 12).await;
    let held = Some(AutomaticSleep::Held(IdleBlocker::ScheduledTasks));
    assert_eq!(console.plan(), held);

    let ended = console.manager.deactivate(console.id, |_| false).await;
    assert_eq!(ended, Ok(0));
    let again = start(&console.manager, dir.path(), 2);
    again.hook(STOP, &[AskFirst::ScheduledTasks]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn text_that_was_not_sent_holds_the_console_until_enter() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    let held = Some(AutomaticSleep::Held(IdleBlocker::UnsentText));
    for key in [&b"x"[..], b"\x1b[A"] {
        console.attachment.write(key).expect("a key");
        free_passes(&console, 12).await;
        assert_eq!(console.plan(), held, "after {key:?}");
    }
    console.attachment.write(b"\r").expect("Enter");
    free_passes(&console, 1).await;
    assert!(matches!(console.plan(), Some(AutomaticSleep::At(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_setting_starts_the_clock_again_and_off_ends_no_console() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    free_passes(&console, 10).await;
    console.follow(false, 10);
    free_passes(&console, 12).await;
    assert_eq!((console.runs(), console.plan()), (true, None));

    console.follow(true, 10);
    free_passes(&console, 10).await;
    console.follow(true, 10);
    free_passes(&console, 10).await;
    assert!(console.runs(), "the setting changed");
    free_passes(&console, 1).await;
    assert!(!console.runs());
}

/// The operator uses the console after the pass found it due.
#[tokio::test(flavor = "multi_thread")]
async fn a_console_used_during_the_pass_keeps_running() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    free_passes(&console, 10).await;
    let looks = std::sync::atomic::AtomicU32::new(0);
    let look = || {
        // The second look is the one before the end.
        if looks.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            console.attachment.write(b"\x1b[A").expect("a key");
        }
        async { Some(nothing_holds()) }
    };
    pass(&console.manager, MINUTE, look).await;
    assert_eq!(looks.into_inner(), 2, "the console was due");
    assert!(console.runs());

    let used = console.manager.console_use(console.id).expect("it runs");
    console.attachment.write(b"x").expect("a key");
    let end = IdleEnd {
        used,
        minutes: Some(10),
    };
    let ended = console.manager.deactivate_idle(console.id, |_| false, end);
    assert_eq!(ended.await, Err(DeactivateError::UsedAgain));
    assert!(console.runs());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_that_slept_does_not_end_a_console() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    free_passes(&console, 1).await;
    let night = Duration::from_hours(8);
    pass(&console.manager, night, || async { Some(nothing_holds()) }).await;
    assert!(console.runs());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pass_that_cannot_look_shows_no_plan() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let console = idle_console(dir.path()).await;
    free_passes(&console, 1).await;
    assert!(console.plan().is_some());
    pass(&console.manager, MINUTE, || async { None }).await;
    assert_eq!(console.plan(), None);
}

#[test]
fn a_blocker_that_ends_and_a_failure_are_told_apart_by_the_clock() {
    let trigger = AutoSleep::default();
    let used = Use {
        turns: 1,
        last_input: None,
        open_request: false,
        always_on: false,
    };
    let setting = Setting::new(true, 10).expect("10 minutes is a valid time");
    trigger.follow(setting, &SessionManager::new());
    let advance = |held| trigger.advance(&[Seen { id: 7, used, held }], MINUTE).0;
    for _ in 0..12 {
        assert_eq!(advance(Some(IdleBlocker::WorkProcesses)), [0_u64; 0]);
    }
    assert_eq!(advance(None), [7], "the end of a work process is no use");
    trigger.start_again(7);
    for _ in 0..10 {
        assert!(advance(None).is_empty(), "one more whole idle time");
    }
    assert_eq!(advance(None), [7]);
}

#[test]
fn the_daemon_follows_its_stored_setting_at_the_start() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let setting = Setting::new(true, 90).expect("90 minutes is a valid time");
    setting.save(dir.path()).expect("the setting is stored");
    let manager = SessionManager::new();
    resume(&manager, dir.path());
    assert_eq!(manager.auto_sleep().setting(), setting);
}

#[test]
fn the_session_list_names_each_plan() {
    let held = [
        (IdleBlocker::AlwaysOn, "always_on"),
        (IdleBlocker::ConversationEnds, "conversation_ends"),
        (IdleBlocker::Working, "working"),
        (IdleBlocker::Waiting, "waiting"),
        (IdleBlocker::UnknownState, "unknown_state"),
        (IdleBlocker::WorkProcesses, "work_processes"),
        (IdleBlocker::ScheduledTasks, "scheduled_tasks"),
        (IdleBlocker::OpenRequest, "open_request"),
        (IdleBlocker::UnsentText, "unsent_text"),
    ];
    for (why, word) in held {
        let plan = serde_json::json!(AutomaticSleep::Held(why));
        assert_eq!(plan, serde_json::json!({ "held": word }));
    }
    let at = serde_json::json!(AutomaticSleep::At(1720));
    assert_eq!(at, serde_json::json!({ "at": 1720 }));
}
