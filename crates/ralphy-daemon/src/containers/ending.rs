//! The stop of the daemon, as the operations on containers see it (ADR-0105 D10).

use std::future::Future;

use tokio::sync::watch;

use crate::mux::Sockets;
use crate::serve::CONTAINERS_WAIT;

/// Says when the daemon stops, and tells its stop which operations still run.
#[derive(Debug, Clone)]
pub(crate) struct Ending {
    stop: watch::Receiver<bool>,
    running: Sockets,
}

impl Ending {
    pub(crate) fn new(stop: watch::Receiver<bool>, running: Sockets) -> Self {
        Self { stop, running }
    }

    /// Of a daemon that no test stops.
    #[cfg(test)]
    pub(super) fn never() -> Self {
        Self::new(watch::Sender::new(false).subscribe(), Sockets::default())
    }

    pub(super) fn has_begun(&self) -> bool {
        *self.stop.borrow()
    }

    /// Ends when the stop begins, and never when nothing can ask for one any more.
    pub(super) async fn begun(&mut self) {
        if self.stop.wait_for(|stop| *stop).await.is_err() {
            std::future::pending::<()>().await;
        }
    }

    /// What `operation` gives. `None` when it still ran [`CONTAINERS_WAIT`] after the stop
    /// began: it is dropped then, and its program ends with it.
    pub(super) async fn or_cut<T>(mut self, operation: impl Future<Output = T>) -> Option<T> {
        let _running = self.running.hold();
        let cut = async {
            self.begun().await;
            tokio::time::sleep(CONTAINERS_WAIT).await;
        };
        tokio::select! {
            biased;
            done = operation => Some(done),
            () = cut => None,
        }
    }
}
