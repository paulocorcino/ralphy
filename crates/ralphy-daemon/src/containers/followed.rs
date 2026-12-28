//! The engines that this daemon follows while a page shows them (ADR-0105 D5,
//! D7). A search that does not find one of them does not take it away.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ralphy_containers::{ContainerOperation, Engine, EngineAnswer};
use ralphy_containers::{EngineError, EngineKind, FoundEngine, IsEnding};

use super::engines::Engines;
use super::{ListKind, ObjectId};

/// An engine that was reached, and whether its reader still reaches it.
#[derive(Debug)]
pub(super) struct Followed {
    engine: FoundEngine,
    /// Why the engine is lost, while it is.
    lost: Mutex<Option<EngineAnswer>>,
}

impl Followed {
    pub(super) fn new(engine: FoundEngine) -> Arc<Self> {
        let lost = Mutex::default();
        Arc::new(Self { engine, lost })
    }

    pub(super) fn engine(&self) -> &FoundEngine {
        &self.engine
    }

    /// The engine did not answer. Whether that is news: its words can differ each
    /// time, and only its state is read again for them.
    pub(super) fn lose(&self, error: EngineError) -> bool {
        let now = self.engine.unread(error);
        let mut lost = lock(&self.lost);
        let news = !lost.as_ref().is_some_and(|before| before.fails_as(&now));
        *lost = Some(now);
        news
    }

    /// The engine answered. Whether it was lost.
    pub(super) fn regain(&self) -> bool {
        lock(&self.lost).take().is_some()
    }
}

/// What the watch knows, shared with the reads of the pages.
#[derive(Debug, Default)]
pub(super) struct Roll(Mutex<Known>);

#[derive(Debug, Default)]
struct Known {
    found: Option<Arc<Engines>>,
    followed: Vec<Arc<Followed>>,
}

impl Roll {
    /// The last search. While a page shows the engines the watch renews it, so a
    /// read does not wait for a new one.
    pub(super) fn found(&self) -> Option<Arc<Engines>> {
        lock(&self.0).found.clone()
    }

    pub(super) fn keep(&self, found: Arc<Engines>) {
        lock(&self.0).found = Some(found);
    }

    pub(super) fn followed(&self) -> Vec<Arc<Followed>> {
        lock(&self.0).followed.clone()
    }

    pub(super) fn follow(&self, followed: Vec<Arc<Followed>>) {
        lock(&self.0).followed = followed;
    }

    pub(super) fn clear(&self) {
        *lock(&self.0) = Known::default();
    }
}

/// Whether `found` reached another engine in place of `old`, or `old` itself at
/// another address.
pub(super) fn is_replaced(old: &Followed, found: &Engines) -> bool {
    let continued = found.iter().any(|new| new.continues(&old.engine));
    !continued && found.iter().any(|new| new.replaces(&old.engine))
}

/// One engine of a read.
pub(super) struct Row {
    engine: FoundEngine,
    followed: Option<Arc<Followed>>,
}

impl Row {
    fn of(engine: &FoundEngine, followed: Option<&Arc<Followed>>) -> Self {
        let engine = engine.clone();
        let followed = followed.cloned();
        Self { engine, followed }
    }

    fn is_of(&self, followed: &Arc<Followed>) -> bool {
        let own = self.followed.as_ref();
        own.is_some_and(|own| Arc::ptr_eq(own, followed))
    }

    /// The last failure of an engine that is lost.
    fn lost(&self) -> Option<EngineAnswer> {
        lock(&self.followed.as_ref()?.lost).clone()
    }

    pub(super) fn found(&self) -> &FoundEngine {
        &self.engine
    }

    /// The engine now. One that is lost is not asked: its last failure is known.
    pub(super) async fn read(self) -> EngineAnswer {
        match self.lost() {
            Some(failure) => failure,
            None => self.engine.read().await,
        }
    }

    /// The engine and what `what` asks of it now, as [`Row::read`].
    pub(super) async fn read_listed(self, what: ListKind) -> EngineAnswer {
        if let Some(failure) = self.lost() {
            return failure;
        }
        match what.objects() {
            Some(objects) => Box::pin(self.engine.read_objects(objects)).await,
            None => self.engine.read_counts().await,
        }
    }

    /// The client of the engine `id`, or the last failure of one that is lost.
    /// `None` when this is another engine.
    pub(super) fn client_of(&self, id: &str) -> Option<Result<Engine, Box<EngineAnswer>>> {
        let (engine, facts) = self.engine.answered()?;
        let is_own = facts.id.as_deref() == Some(id);
        is_own.then(|| match self.lost() {
            Some(failure) => Err(Box::new(failure)),
            None => Ok(engine.clone()),
        })
    }

    /// The kind of the engine; `None` for one that did not answer the search.
    pub(super) fn kind(&self) -> Option<EngineKind> {
        self.engine.answered().map(|(_, facts)| facts.kind)
    }

    pub(super) async fn operate(
        &self,
        id: &ObjectId,
        operation: ContainerOperation,
        is_ending: IsEnding<'_>,
        left_stopped: &AtomicBool,
    ) -> Result<(), EngineError> {
        let engine = &self.engine;
        let done = engine.operate(id.as_str(), operation, is_ending, left_stopped);
        done.await
    }

    /// The engine did not answer the call.
    pub(super) fn unread(&self, error: EngineError) -> EngineAnswer {
        self.engine.unread(error)
    }
}

/// The engines that `found` holds, and the followed ones that it does not. The
/// failure of a followed engine is no row of its own.
pub(super) fn rows(found: &Engines, followed: &[Arc<Followed>]) -> Vec<Row> {
    let current = || followed.iter().filter(|old| !is_replaced(old, found));
    let mut rows: Vec<Row> = Vec::new();
    for engine in found.iter() {
        let reached = current().find(|old| engine.continues(&old.engine));
        let failing = current().find(|old| engine.fails_at(&old.engine));
        match failing {
            Some(old) if rows.iter().any(|row| row.is_of(old)) => {}
            Some(old) => rows.push(Row::of(&old.engine, Some(old))),
            None => rows.push(Row::of(engine, reached)),
        }
    }
    for old in current() {
        if !rows.iter().any(|row| row.is_of(old)) {
            rows.push(Row::of(&old.engine, Some(old)));
        }
    }
    rows
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
