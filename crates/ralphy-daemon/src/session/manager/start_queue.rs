//! The one queue every console start waits in (ADR-0083 D12): at most
//! [`MAX_STARTS`] at once, a click before a background start, first come
//! first served within one priority.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{oneshot, watch};

/// How many consoles start at the same time; tuned by measurement (D12).
pub(super) const MAX_STARTS: usize = 2;

/// How long a start with no output holds its permit.
pub(super) const START_LIMIT: Duration = Duration::from_secs(15);

/// Who asked for a start: the operator's click goes before the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPriority {
    Clicked,
    Background,
}

#[derive(Default)]
struct Waiting {
    running: usize,
    clicked: VecDeque<oneshot::Sender<StartPermit>>,
    background: VecDeque<oneshot::Sender<StartPermit>>,
}

impl Waiting {
    fn next(&mut self) -> Option<oneshot::Sender<StartPermit>> {
        self.clicked
            .pop_front()
            .or_else(|| self.background.pop_front())
    }
}

/// The queue; a clone shares it.
#[derive(Clone, Default)]
pub(super) struct StartQueue {
    waiting: Arc<Mutex<Waiting>>,
}

/// The right to start one console; dropping it lets the next start go.
#[must_use = "a start runs while its permit is held"]
pub struct StartPermit {
    waiting: Arc<Mutex<Waiting>>,
}

impl std::fmt::Debug for StartPermit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartPermit").finish_non_exhaustive()
    }
}

impl StartQueue {
    /// Wait for a free start slot. A cancelled wait loses no slot: a permit
    /// sent to a dropped waiter is dropped and passes on.
    pub(super) async fn admit(&self, priority: StartPriority) -> StartPermit {
        let receiver = {
            let mut waiting = self.lock();
            let queued = !waiting.clicked.is_empty() || !waiting.background.is_empty();
            if waiting.running < MAX_STARTS && !queued {
                waiting.running += 1;
                return self.permit();
            }
            let (sender, receiver) = oneshot::channel();
            match priority {
                StartPriority::Clicked => waiting.clicked.push_back(sender),
                StartPriority::Background => waiting.background.push_back(sender),
            }
            receiver
        };
        match receiver.await {
            Ok(permit) => permit,
            // The sender only goes with the queue, which `self` still holds.
            Err(_) => unreachable!("a waiting start is never dropped while the queue lives"),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn permit(&self) -> StartPermit {
        StartPermit {
            waiting: Arc::clone(&self.waiting),
        }
    }
}

impl Drop for StartPermit {
    fn drop(&mut self) {
        let next = {
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            let next = waiting.next();
            if next.is_none() {
                waiting.running -= 1;
            }
            next
        };
        let Some(next) = next else { return };
        let permit = StartPermit {
            waiting: Arc::clone(&self.waiting),
        };
        if let Err(unclaimed) = next.send(permit) {
            // The waiter was cancelled: this drop passes the slot on again.
            drop(unclaimed);
        }
    }
}

/// Hold `permit` until the session shows its first output, ends, or
/// [`START_LIMIT`] passes.
pub(super) async fn hold_until_started(permit: StartPermit, mut started: watch::Receiver<bool>) {
    // Err: the session ended, or the limit passed; either way the start is over.
    if tokio::time::timeout(START_LIMIT, started.wait_for(|seen| *seen))
        .await
        .is_err()
    {
        tracing::debug!("a console start showed no output in time");
    }
    drop(permit);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn try_admit(
        queue: &StartQueue,
        priority: StartPriority,
    ) -> tokio::task::JoinHandle<StartPermit> {
        let queue = queue.clone();
        tokio::spawn(async move { queue.admit(priority).await })
    }

    async fn settle() {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_start_queue_runs_two_at_most() {
        let queue = StartQueue::default();
        let mut handles: Vec<_> = (0..5)
            .map(|_| try_admit(&queue, StartPriority::Background))
            .collect();
        let mut held = Vec::new();
        for _ in 0..5 {
            settle().await;
            let (done, rest): (Vec<_>, Vec<_>) = handles
                .into_iter()
                .partition(tokio::task::JoinHandle::is_finished);
            handles = rest;
            for handle in done {
                held.push(handle.await.expect("admit task"));
            }
            assert!(held.len() <= 2, "{} starts hold a permit", held.len());
            assert_eq!(held.len(), 2.min(held.len() + handles.len()));
            held.pop();
        }
        assert!(handles.is_empty(), "every start was admitted in the end");
    }

    #[tokio::test(start_paused = true)]
    async fn a_click_goes_before_a_waiting_background_start() {
        let queue = StartQueue::default();
        let first = queue.admit(StartPriority::Background).await;
        let second = queue.admit(StartPriority::Background).await;
        let background = try_admit(&queue, StartPriority::Background);
        let background_too = try_admit(&queue, StartPriority::Background);
        settle().await;
        let clicked = try_admit(&queue, StartPriority::Clicked);
        settle().await;
        drop(first);
        settle().await;
        assert!(clicked.is_finished(), "the click starts first");
        assert!(!background.is_finished() && !background_too.is_finished());
        drop(second);
        settle().await;
        assert!(background.is_finished(), "then the first background start");
        assert!(!background_too.is_finished());
    }

    #[tokio::test(start_paused = true)]
    async fn a_start_ends_at_the_first_output_or_after_15_seconds() {
        let queue = StartQueue::default();
        let (output, started) = watch::channel(false);
        let holder = tokio::spawn(hold_until_started(
            queue.admit(StartPriority::Clicked).await,
            started,
        ));
        let (_silent_output, silent) = watch::channel(false);
        let silent_holder = tokio::spawn(hold_until_started(
            queue.admit(StartPriority::Clicked).await,
            silent,
        ));
        let waiter = try_admit(&queue, StartPriority::Clicked);
        settle().await;
        assert!(!holder.is_finished() && !waiter.is_finished());
        output.send_replace(true);
        settle().await;
        assert!(holder.is_finished(), "the first output ends the start");
        assert!(waiter.is_finished(), "and frees its slot");
        let after = try_admit(&queue, StartPriority::Clicked);
        tokio::time::sleep(Duration::from_secs(14)).await;
        settle().await;
        assert!(
            !silent_holder.is_finished(),
            "a silent start holds until 15 s"
        );
        assert!(!after.is_finished());
        tokio::time::sleep(Duration::from_secs(1)).await;
        settle().await;
        assert!(silent_holder.is_finished(), "a silent start ends at 15 s");
        assert!(after.is_finished());
    }
}
