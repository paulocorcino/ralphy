//! The reader of one engine while a page shows it (ADR-0105 D13): its event
//! stream, opened again when it ends or when the engine stops answering.

use futures_util::StreamExt as _;
use ralphy_containers::{Engine, EngineFacts, WatchTimes};
use tokio::sync::watch;
use tokio::time::Instant;

use super::feed::{EngineId, Known};

pub(super) struct Reader {
    engine: Engine,
    id: EngineId,
    limited: bool,
    times: WatchTimes,
    known: watch::Sender<Known>,
    /// Marks the lists of the engine as changed; [`Reader::tell`] groups the marks.
    changed: watch::Sender<()>,
}

/// Whether the engine answered last time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    Up,
    Down,
}

impl Reader {
    pub(super) fn new(
        engine: Engine,
        facts: &EngineFacts,
        times: WatchTimes,
        known: watch::Sender<Known>,
    ) -> Self {
        Self {
            engine,
            id: facts.id.clone(),
            limited: facts.limited,
            times,
            known,
            changed: watch::Sender::new(()),
        }
    }

    /// Reads until it is dropped.
    pub(super) async fn run(self) {
        tokio::join!(self.tell(), self.keep_open(), self.read_limited());
    }

    fn mark(&self) {
        self.changed.send_replace(());
    }

    /// Tells the pages once about the marks that come within the group time.
    async fn tell(&self) {
        let mut marks = self.changed.subscribe();
        while marks.changed().await.is_ok() {
            tokio::time::sleep(self.times.group).await;
            marks.mark_unchanged();
            self.known.send_modify(|known| {
                *known.changes.entry(self.id.clone()).or_default() += 1;
            });
        }
    }

    /// Opens the event stream, and opens it again each time it is lost.
    async fn keep_open(&self) {
        let mut standing = Standing::Up;
        loop {
            let opened = Instant::now();
            tokio::select! {
                biased;
                () = self.hear() => {}
                () = self.check(&mut standing) => {}
            }
            // The engine may be gone: the page reads why, once.
            if standing == Standing::Up {
                self.mark();
            }
            standing = Standing::Down;
            tokio::time::sleep_until(opened + self.times.reopen).await;
        }
    }

    /// Marks each change, until the stream ends.
    async fn hear(&self) {
        let mut changes = self.engine.changes();
        while let Some(Ok(())) = changes.next().await {
            self.mark();
        }
    }

    /// Checks the engine until it does not answer. The first answer is a mark: the
    /// changes made before the stream was open sent no event to it.
    async fn check(&self, standing: &mut Standing) {
        let mut first = true;
        while self.engine.ping().await.is_ok() {
            *standing = Standing::Up;
            if std::mem::take(&mut first) {
                self.mark();
            }
            tokio::time::sleep(self.times.ping).await;
        }
    }

    /// A limited engine may send no event, so its lists are read on a timer.
    async fn read_limited(&self) {
        if !self.limited {
            return;
        }
        loop {
            tokio::time::sleep(self.times.limited).await;
            self.mark();
        }
    }
}
