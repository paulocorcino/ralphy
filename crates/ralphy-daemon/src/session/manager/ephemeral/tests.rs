use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use super::*;
use crate::session::console_spec;

type Ended = Arc<Mutex<Vec<ContainerShell>>>;

/// A manager that keeps the shells it cleaned up, after `takes` each.
fn manager(takes: Duration) -> (Arc<SessionManager>, Ended) {
    let ended = Ended::default();
    let list = Arc::clone(&ended);
    let end: EndShell = Arc::new(move |shell| {
        let list = Arc::clone(&list);
        Box::pin(async move {
            tokio::time::sleep(takes).await;
            list.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(shell);
            Ok(())
        })
    });
    (Arc::new(SessionManager::new().with_shell_end(end)), ended)
}

fn shell() -> ContainerShell {
    ContainerShell {
        engine: "engine-1".to_owned(),
        container: "c1".to_owned(),
        token: "0a".repeat(16),
    }
}

fn open(manager: &Arc<SessionManager>) -> (SessionId, Attachment) {
    let spec = console_spec(std::env::temp_dir(), 24, 80, None);
    let opened = manager.spawn_shell(shell(), spec);
    opened.expect("the platform shell must spawn")
}

/// Moves the clock of the tasks; the client is a real process.
async fn later(time: Duration) {
    // The tasks see the last attach or detach first.
    tokio::time::sleep(Duration::from_millis(50)).await;
    tokio::time::pause();
    tokio::time::advance(time).await;
    tokio::time::resume();
    tokio::time::sleep(Duration::from_millis(50)).await;
}

async fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < until, "not in time: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_shell_with_no_page_ends_after_its_time() {
    let (manager, ended) = manager(Duration::ZERO);
    let cleaned = || ended.lock().expect("the list").clone();
    let (id, page) = open(&manager);
    later(Duration::from_hours(1)).await;
    assert!(manager.get(id).is_some(), "it has a page");

    drop(page);
    later(Duration::from_mins(14)).await;
    let page = manager.attach(id, false).expect("a page comes back");
    later(Duration::from_mins(14)).await;
    let watcher = manager.watch(id, None).expect("another page watches");
    drop(page);
    later(Duration::from_mins(20)).await;
    assert!(manager.get(id).is_some(), "a page that watches is a page");

    drop(watcher);
    later(Duration::from_mins(14)).await;
    assert!(manager.get(id).is_some(), "the time starts again");
    assert_eq!(cleaned(), []);
    later(Duration::from_mins(2)).await;
    assert!(manager.get(id).is_none(), "it had no page for 15 minutes");
    wait_for("the cleanup", || cleaned() == [shell()]).await;
}

#[tokio::test]
async fn a_stop_waits_for_the_cleanup_of_each_shell() {
    let (manager, ended) = manager(Duration::from_millis(300));
    let (id, page) = open(&manager);
    drop(page);
    manager.end_shells().await;
    assert!(manager.get(id).is_none());
    assert_eq!(*ended.lock().expect("the list"), [shell()]);
}
