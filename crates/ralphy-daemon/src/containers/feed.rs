//! What the pages that show the engines hear (ADR-0105 D13, D14). One task per
//! daemon watches the engines and samples their load; it starts with the first
//! subscription and ends with the last one, and nothing is read without it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use futures_util::future::join_all;
use ralphy_containers::{ContainerLoad, Engine, EngineFacts, LoadSample};
use tokio::sync::{watch, Notify};
use tokio::task::{AbortHandle, JoinSet};

use super::{reader, Containers};
use crate::sampler::Sampler;

/// The ID that an engine says, or `None` for one that says none.
pub(crate) type EngineId = Option<String>;

#[derive(Debug, Default)]
pub(super) struct Feed {
    known: watch::Sender<Known>,
    watch: Mutex<Weak<Watch>>,
}

/// What the last reads found.
#[derive(Debug, Default)]
pub(super) struct Known {
    /// How many times the lists of each engine changed.
    pub(super) changes: BTreeMap<EngineId, u64>,
    load: Option<Arc<Load>>,
}

impl Known {
    /// The lists of `engine` may have changed.
    pub(super) fn change(&mut self, engine: EngineId) {
        *self.changes.entry(engine).or_default() += 1;
    }
}

/// One load sample of every engine that has one.
#[derive(Debug, PartialEq, serde::Serialize)]
pub(crate) struct Load {
    pub(crate) at_ms: i64,
    pub(crate) engines: Vec<EngineLoad>,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub(crate) struct EngineLoad {
    pub(crate) id: EngineId,
    pub(crate) containers: Vec<ContainerLoad>,
}

/// The task that reads, while a subscription holds it.
#[derive(Debug)]
struct Watch(AbortHandle);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// A page that shows the engines. The reads last while one lives.
#[derive(Debug)]
pub(crate) struct Subscription {
    known: watch::Receiver<Known>,
    /// What this page has heard.
    changes: BTreeMap<EngineId, u64>,
    load: Option<Arc<Load>>,
    _watch: Arc<Watch>,
}

/// One thing a page has to hear.
#[derive(Debug)]
pub(crate) enum News {
    /// The lists of this engine may have changed.
    Changed(EngineId),
    Load(Arc<Load>),
}

impl Feed {
    /// What the reads tell the pages through.
    pub(super) fn known(&self) -> watch::Sender<Known> {
        self.known.clone()
    }
}

impl Containers {
    /// Watches the engines while the subscription lives. The last load is news at
    /// once, and a change is news from now on.
    pub(crate) fn subscribe(self: &Arc<Self>) -> Subscription {
        let mut held = self
            .feed
            .watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let watch = held.upgrade().unwrap_or_else(|| {
            self.feed.known.send_replace(Known::default());
            Arc::new(Watch(tokio::spawn(run(Arc::clone(self))).abort_handle()))
        });
        *held = Arc::downgrade(&watch);
        let known = self.feed.known.subscribe();
        let changes = known.borrow().changes.clone();
        Subscription {
            known,
            changes,
            load: None,
            _watch: watch,
        }
    }
}

impl Subscription {
    /// Waits for news, and gives all there is.
    pub(crate) async fn news(&mut self) -> Vec<News> {
        loop {
            let news = self.unheard();
            if !news.is_empty() {
                return news;
            }
            if self.known.changed().await.is_err() {
                // The daemon is ending, and the socket with it.
                std::future::pending::<()>().await;
            }
        }
    }

    fn unheard(&mut self) -> Vec<News> {
        let known = self.known.borrow_and_update();
        let mut news = Vec::new();
        for (engine, times) in &known.changes {
            if self.changes.insert(engine.clone(), *times) != Some(*times) {
                news.push(News::Changed(engine.clone()));
            }
        }
        if known.load != self.load {
            self.load.clone_from(&known.load);
            news.extend(self.load.clone().map(News::Load));
        }
        news
    }
}

/// Reads for the pages until it is aborted.
async fn run(containers: Arc<Containers>) {
    let due = Arc::new(Notify::new());
    let tell = Arc::clone(&due);
    let sampler = Sampler::new(Arc::new(move |_: &_| tell.notify_one()));
    let _hold = sampler.hold((), containers.search.limits().watch.load);
    let mut watched = Watched::default();
    loop {
        if containers.enabled() {
            watched.follow(&containers).await;
            watched.sample(&containers).await;
        } else {
            watched = Watched::default();
            containers.feed.known.send_modify(|known| known.load = None);
        }
        due.notified().await;
    }
}

/// The engines that answered a search since the view was opened or turned on.
#[derive(Default)]
struct Watched {
    searched: bool,
    engines: Vec<Sampled>,
    /// One reader per engine. They end when this is dropped.
    readers: JoinSet<()>,
}

struct Sampled {
    engine: Engine,
    facts: EngineFacts,
    last: Option<LoadSample>,
}

impl Watched {
    /// Starts a reader for each engine that has none. Only the first call makes a
    /// search; a later one takes what a read of the page found meanwhile.
    async fn follow(&mut self, containers: &Containers) {
        let found = if self.searched {
            containers.found.get_if_read(&()).await
        } else {
            self.searched = true;
            let found = containers.engines().await;
            found
                .inspect_err(|e| tracing::warn!(error = format!("{e:#}"), "no engine is watched"))
                .ok()
        };
        let found = found.iter().flat_map(|found| found.iter());
        for (engine, facts) in found.filter_map(|engine| engine.answered()) {
            if self.engines.iter().any(|old| old.facts.id == facts.id) {
                continue;
            }
            let known = containers.feed.known.clone();
            let times = containers.search.limits().watch;
            let reader = reader::Reader::new(engine.clone(), facts, times, known);
            self.readers.spawn(reader.run());
            self.engines.push(Sampled {
                engine: engine.clone(),
                facts: facts.clone(),
                last: None,
            });
        }
    }

    /// Takes one load sample of every engine whose load is that of its containers.
    async fn sample(&mut self, containers: &Containers) {
        let limit = containers.search.limits().watch.load;
        let engines = self.engines.iter_mut().filter(|one| !one.facts.limited);
        let reads: Vec<_> = engines.map(|one| one.sample(limit)).collect();
        if reads.is_empty() {
            return;
        }
        let engines = join_all(reads).await.into_iter().flatten().collect();
        let load = Load {
            at_ms: jiff::Timestamp::now().as_millisecond(),
            engines,
        };
        let load = Some(Arc::new(load));
        containers.feed.known.send_modify(|known| known.load = load);
    }
}

impl Sampled {
    /// `None` when the engine did not answer within `limit`: one that hangs must
    /// not hold back the load of the others.
    async fn sample(&mut self, limit: Duration) -> Option<EngineLoad> {
        let sample = tokio::time::timeout(limit, self.engine.load(self.last.as_ref())).await;
        let sample = match sample {
            Ok(Ok(sample)) => sample,
            Ok(Err(error)) => {
                tracing::debug!(%error, "an engine gave no load");
                return None;
            }
            Err(_elapsed) => {
                tracing::debug!("an engine gave no load in time");
                return None;
            }
        };
        let containers = sample.containers.clone();
        self.last = Some(sample);
        let id = self.facts.id.clone();
        Some(EngineLoad { id, containers })
    }
}
