//! The reader of one engine while a page shows it (ADR-0105 D13): its event
//! stream, opened again when it ends or when the engine stops answering.

use std::sync::Arc;

use futures_util::StreamExt as _;
use ralphy_containers::{Engine, EngineError, EngineFacts, EngineKind, WatchTimes};
use tokio::sync::watch;
use tokio::time::Instant;

use super::feed::{EngineId, Known};
use super::followed::Followed;

pub(super) struct Reader {
    followed: Arc<Followed>,
    engine: Engine,
    id: EngineId,
    kind: EngineKind,
    limited: bool,
    times: WatchTimes,
    known: watch::Sender<Known>,
    /// Marks the lists of the engine as changed; [`Reader::tell`] groups the marks.
    changed: watch::Sender<()>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        tracing::debug!(id = ?self.id, kind = ?self.kind, "stopped watching a container engine");
    }
}

impl Reader {
    pub(super) fn new(
        followed: Arc<Followed>,
        (engine, facts): (&Engine, &EngineFacts),
        times: WatchTimes,
        known: watch::Sender<Known>,
    ) -> Self {
        tracing::debug!(id = ?facts.id, kind = ?facts.kind, "started watching a container engine");
        Self {
            followed,
            engine: engine.clone(),
            id: facts.id.clone(),
            kind: facts.kind,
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
            self.known
                .send_modify(|known| known.change(self.id.clone()));
        }
    }

    /// Opens the event stream, and opens it again each time it is lost. The page
    /// reads once why an engine is lost.
    async fn keep_open(&self) {
        loop {
            let opened = Instant::now();
            let answer = tokio::select! {
                biased;
                () = self.hear() => self.engine.ping().await,
                error = self.check() => Err(error),
            };
            let news = match answer {
                Ok(()) => self.followed.regain(),
                Err(error) => self.followed.lose(error),
            };
            if news {
                self.mark();
            }
            tokio::time::sleep_until(opened + self.times.reopen).await;
            tracing::debug!(id = ?self.id, kind = ?self.kind, "reconnecting to a container engine");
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
    async fn check(&self) -> EngineError {
        let mut first = true;
        loop {
            if let Err(error) = self.engine.ping().await {
                return error;
            }
            let back = self.followed.regain();
            if std::mem::take(&mut first) || back {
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
