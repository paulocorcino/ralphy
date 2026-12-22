use ralphy_pty::{CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};

use super::*;

/// A console whose child prints `CHILD-OUTPUT`, and its writer.
fn started(manager: &Arc<SessionManager>) -> (SessionId, Attachment) {
    let spec = console_spec(std::env::temp_dir(), 24, 80, Some("echo CHILD-OUTPUT"));
    let label = || "console".to_owned();
    manager
        .spawn_attached("~".to_owned(), label(), label(), None, None, None, spec)
        .expect("the platform shell must spawn")
}

fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// The writer's output until it holds `needle`.
async fn read_until(att: &mut Attachment, needle: &[u8]) {
    let mut seen = att.snapshot.clone();
    let read = async {
        while !holds(&seen, needle) {
            seen.extend_from_slice(&att.rx.recv().await.expect("live output"));
        }
    };
    let read = tokio::time::timeout(std::time::Duration::from_secs(20), read).await;
    assert!(read.is_ok(), "no such output in 20 s");
}

/// `ConPTY` runs the child only after the answer, so the child's output says
/// that the daemon answered.
#[tokio::test]
async fn a_writer_that_leaves_without_an_answer_leaves_it_to_the_daemon() {
    let manager = Arc::new(SessionManager::new());
    let (id, mut writer) = started(&manager);
    read_until(&mut writer, CURSOR_POSITION_REQUEST).await;
    let mut watcher = manager.watch(id, None).expect("the console runs");
    drop(writer);
    read_until(&mut watcher, b"CHILD-OUTPUT").await;
    manager.close(id);
}

#[tokio::test]
async fn an_answer_of_the_writer_is_not_sent_again() {
    let manager = Arc::new(SessionManager::new());
    let (id, mut writer) = started(&manager);
    read_until(&mut writer, CURSOR_POSITION_REQUEST).await;
    writer.sess.answer(CURSOR_POSITION_REPLY);
    writer
        .write(CURSOR_POSITION_REPLY)
        .expect("the reply is written");
    assert!(writer
        .sess
        .unanswered
        .lock()
        .expect("unpoisoned")
        .is_empty());
    manager.close(id);
}
