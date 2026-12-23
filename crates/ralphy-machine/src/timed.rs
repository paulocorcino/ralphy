//! A read that can block runs off the caller's thread with a time limit
//! (ADR-0107 D5); past it, the value is unknown for that read.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use crate::{Known, Unknown};

/// How long the sampler waits for a read that can block.
pub(crate) const TIME_LIMIT: Duration = Duration::from_secs(1);

/// One source whose read may block. At most one of its reads runs at a time:
/// while a read is still blocked, the next one is unknown at once, so a stuck
/// source never piles up threads.
#[derive(Debug)]
pub(crate) struct Timed {
    limit: Duration,
    waiting: Arc<AtomicBool>,
}

impl Timed {
    pub(crate) fn new(limit: Duration) -> Self {
        Self {
            limit,
            waiting: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Runs `read` on its own thread and waits for it at most the limit.
    pub(crate) fn read<T, F>(&self, read: F) -> Known<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Known<T> + Send + 'static,
    {
        if self.waiting.swap(true, Ordering::AcqRel) {
            return Err(Unknown::TimedOut);
        }
        let (answer, answered) = mpsc::sync_channel(1);
        let waiting = Arc::clone(&self.waiting);
        let spawned = std::thread::Builder::new()
            .name("ralphy-machine-read".to_owned())
            .spawn(move || {
                // Past the limit the caller stopped waiting: the late value is dropped.
                if let Err(late) = answer.send(read()) {
                    drop(late.0);
                }
                waiting.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.waiting.store(false, Ordering::Release);
            return Err(Unknown::Failed);
        }
        answered
            .recv_timeout(self.limit)
            .unwrap_or(Err(Unknown::TimedOut))
    }

    /// Whether a read past its limit still runs.
    #[cfg(test)]
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests;
