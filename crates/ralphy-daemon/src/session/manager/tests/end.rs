use std::time::Duration;

use ralphy_pty::{CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};
use serde_json::{json, Value};

use super::*;
use crate::audit::Audit;

const WAIT: Duration = Duration::from_secs(30);

/// The `session_test_child` binary. `CARGO_BIN_EXE_*` is set only for
/// integration tests, so it is found in the profile folder above this test's
/// own binary, where cargo puts the package's binaries (cargo 1.100 keeps the
/// test binary deeper, under `build/`).
fn test_child() -> PathBuf {
    let exe = std::env::current_exe().expect("this test's binary");
    let name = format!("session_test_child{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join(&name))
        .find(|child| child.is_file())
        .expect("cargo built session_test_child for the integration tests")
}

fn child_spec() -> SessionSpec {
    SessionSpec {
        program: test_child().into(),
        args: Vec::new(),
        cwd: std::env::temp_dir(),
        rows: 24,
        cols: 80,
        env: Vec::new(),
        name: None,
        status: None,
        unreported_reason: None,
        start_notice: None,
    }
}

/// Launch the test child and wait until it reads its input.
async fn launch(manager: &Arc<SessionManager>) -> (SessionId, Attachment) {
    let (id, mut attach) = manager
        .spawn_attached(
            "owner/end".to_owned(),
            "console".to_owned(),
            "console".to_owned(),
            None,
            None,
            None,
            child_spec(),
        )
        .expect("the test child spawns");
    let mut seen = String::from_utf8_lossy(&attach.snapshot).into_owned();
    answer_cursor(&attach, &attach.snapshot.clone());
    let deadline = tokio::time::Instant::now() + WAIT;
    while !seen.contains("READY") {
        let next = tokio::time::timeout_at(deadline, attach.rx.recv()).await;
        let Ok(next) = next else {
            panic!("the child did not say READY in 30 s: {seen:?}");
        };
        match next {
            Ok(chunk) => {
                answer_cursor(&attach, &chunk);
                seen.push_str(&String::from_utf8_lossy(&chunk));
            }
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => panic!("the child output closed"),
        }
    }
    (id, attach)
}

fn answer_cursor(attach: &Attachment, bytes: &[u8]) {
    if bytes
        .windows(CURSOR_POSITION_REQUEST.len())
        .any(|w| w == CURSOR_POSITION_REQUEST)
    {
        attach
            .write(CURSOR_POSITION_REPLY)
            .expect("the reply is written");
    }
}

async fn wait_for_the_end(attach: &Attachment) {
    tokio::time::timeout(WAIT, attach.evict.notify.notified())
        .await
        .expect("the console ends within 30 s");
    assert_eq!(attach.evict.reason(), Some(EndReason::ChildExited));
}

/// The end frame's fields after the reason.
fn frame_fields(attach: &Attachment) -> Value {
    Value::Object(attach.end().frame_fields())
}

#[tokio::test]
async fn a_console_whose_child_exits_with_3_ends_with_code_3_and_cause_exited() {
    let manager = Arc::new(SessionManager::new());
    let (_id, attach) = launch(&manager).await;
    attach.write(b"exit 3\r").expect("the line is written");
    wait_for_the_end(&attach).await;
    assert_eq!(
        frame_fields(&attach),
        json!({ "exit_code": 3, "cause": "exited" })
    );
}

#[tokio::test]
async fn a_closed_console_ends_with_cause_closed() {
    let manager = Arc::new(SessionManager::new());
    let (id, attach) = launch(&manager).await;
    assert!(manager.close(id), "the console was live");
    wait_for_the_end(&attach).await;
    assert_eq!(frame_fields(&attach), json!({ "cause": "closed" }));
}

/// The `console_end` lines of the log at `path`, once there are `count`.
async fn end_lines(path: &std::path::Path, count: usize) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let ends: Vec<Value> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|l| l.get("event").and_then(Value::as_str) == Some("console_end"))
            .collect();
        if ends.len() >= count || tokio::time::Instant::now() > deadline {
            return ends;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_audit_log_has_a_console_end_line_for_each_launch() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let audit = Arc::new(Audit::in_dir(Some(dir.path().to_path_buf())));
    let manager = Arc::new(SessionManager::new().with_audit(audit));
    let (exiting, exits) = launch(&manager).await;
    let (closing, _closes) = launch(&manager).await;
    exits.write(b"exit 3\r").expect("the line is written");
    wait_for_the_end(&exits).await;
    assert!(manager.close(closing), "the console was live");
    let log = crate::audit::log_path_in(dir.path());
    let mut ends = end_lines(&log, 2).await;
    let field = |l: &Value, key: &str| l.get(key).cloned().unwrap_or(Value::Null);
    ends.sort_by_key(|l| field(l, "session").as_u64());
    let shown: Vec<Value> = ends
        .iter()
        .map(|l| {
            let [s, r, e, c] = ["session", "repo", "exit_code", "cause"].map(|k| field(l, k));
            json!([s, r, e, c])
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            json!([exiting, "owner/end", 3, "exited"]),
            json!([closing, "owner/end", null, "closed"]),
        ],
        "one end line for each launch: {ends:?}"
    );
}
