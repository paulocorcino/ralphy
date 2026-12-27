use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use super::*;
use crate::session::console_spec;

type Ended = Arc<Mutex<Vec<ContainerShell>>>;

/// A manager that keeps the shells it cleaned up, after `takes` each.
fn manager(takes: Duration) -> (Arc<SessionManager>, Ended) {
    let ended = Ended::default();
    let list = Arc::clone(&ended);
    let answers = watch::Sender::default().subscribe();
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
    let cleanup = ShellCleanup { end, answers };
    (
        Arc::new(SessionManager::new().with_shell_cleanup(cleanup)),
        ended,
    )
}

/// How often a cleanup was tried, and whether the next one works.
#[derive(Default)]
struct Tries {
    made: AtomicUsize,
    works: AtomicBool,
    is_final: AtomicBool,
}

impl Tries {
    fn manager(self: &Arc<Self>, answers: &watch::Sender<Answers>) -> Arc<SessionManager> {
        let tries = Arc::clone(self);
        let end: EndShell = Arc::new(move |_shell| {
            let tries = Arc::clone(&tries);
            Box::pin(async move {
                tries.made.fetch_add(1, Ordering::SeqCst);
                let works = tries.works.load(Ordering::SeqCst);
                if works {
                    return Ok(());
                }
                let is_final = tries.is_final.load(Ordering::SeqCst);
                let error = anyhow::anyhow!("a process is left");
                Err(ShellLeft {
                    is_final,
                    ..error.into()
                })
            })
        });
        let answers = answers.subscribe();
        let cleanup = ShellCleanup { end, answers };
        Arc::new(SessionManager::new().with_shell_cleanup(cleanup))
    }

    fn made(&self) -> usize {
        self.made.load(Ordering::SeqCst)
    }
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

#[tokio::test]
async fn no_task_of_a_shell_is_left_after_its_end() {
    let alive = || {
        tokio::runtime::Handle::current()
            .metrics()
            .num_alive_tasks()
    };
    assert_eq!(alive(), 0);
    let (manager, ended) = manager(Duration::ZERO);
    let (id, page) = open(&manager);
    assert!(alive() > 0, "a shell has its tasks");
    assert!(manager.close(id));
    drop(page);
    wait_for("the end of the tasks", || alive() == 0).await;
    assert_eq!(*ended.lock().expect("the list"), [shell()]);
}

#[tokio::test]
async fn a_failed_cleanup_is_tried_again() {
    tried_again(true).await;
    tried_again(false).await;
}

/// Tries that fail, with the last one that `works` or not.
async fn tried_again(works: bool) {
    let tries = Arc::new(Tries::default());
    let answers = watch::Sender::<Answers>::default();
    let answer = |engine: &str| {
        answers.send_modify(|answers| *answers.entry(engine.to_owned()).or_default() += 1);
    };
    // An answer before the end is no news.
    answer("engine-1");
    let manager = tries.manager(&answers);
    let (id, page) = open(&manager);
    assert!(manager.close(id));
    wait_for("the first try", || tries.made() == 1).await;
    drop(page);
    let stop = tokio::time::timeout(Duration::from_secs(2), manager.end_shells());
    assert!(stop.await.is_ok(), "a stop does not wait for the next try");

    for (seconds, made) in [(3, 1), (2, 2), (29, 2), (2, 3), (118, 3), (3, 4), (3600, 4)] {
        later(Duration::from_secs(seconds)).await;
        assert_eq!(tries.made(), made, "{seconds} s later");
    }
    answer("another");
    later(Duration::from_mins(1)).await;
    assert_eq!(tries.made(), 4, "another engine answered");
    for made in 5..=13 {
        answer("engine-1");
        wait_for("the try after an answer", || tries.made() == made).await;
        later(Duration::from_hours(1)).await;
        assert_eq!(tries.made(), made, "no answer came");
        assert_eq!(manager.custody.left_shells(), [shell()]);
    }

    tries.works.store(works, Ordering::SeqCst);
    answer("engine-1");
    wait_for("the end", || manager.custody.left_shells().is_empty()).await;
    answer("engine-1");
    later(Duration::from_hours(1)).await;
    assert_eq!(tries.made(), 14, "ten answers are tried");
}

#[tokio::test]
async fn a_cleanup_that_cannot_work_is_not_tried_again() {
    let tries = Arc::new(Tries::default());
    tries.is_final.store(true, Ordering::SeqCst);
    let answers = watch::Sender::<Answers>::default();
    let manager = tries.manager(&answers);
    let (id, page) = open(&manager);
    assert!(manager.close(id));
    drop(page);
    wait_for("the first try", || tries.made() == 1).await;
    wait_for("the end", || manager.custody.left_shells().is_empty()).await;
    later(Duration::from_mins(3)).await;
    assert_eq!(tries.made(), 1);
}
