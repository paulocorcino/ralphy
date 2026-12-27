//! What one search found (ADR-0105 D5), and the engine that answers after it.

use std::sync::Arc;

use ralphy_containers::{EngineSearch, FoundEngine, LateEngine, TriedAddress};
use tokio::sync::{watch, SetOnce};
use tokio::time::Instant;

use super::failures::{Failing, Failures};
use super::feed::Known;
use super::followed::Followed;
use crate::session::Answers;

#[derive(Debug)]
pub(super) struct Engines {
    in_time: Vec<FoundEngine>,
    /// Empty until the engine that was still asked has answered or failed.
    late: SetOnce<Late>,
}

#[derive(Debug)]
struct Late {
    engines: Vec<FoundEngine>,
    /// Those of the whole search.
    failing: Vec<Failing>,
    /// When the search asked no engine any more.
    ended: Instant,
}

impl Late {
    fn now(in_time: &[FoundEngine], engines: Vec<FoundEngine>, failures: &Failures) -> Self {
        Self {
            failing: failures.take(in_time.iter().chain(&engines)),
            engines,
            ended: Instant::now(),
        }
    }
}

impl Engines {
    pub(super) fn iter(&self) -> impl Iterator<Item = &FoundEngine> {
        self.in_time
            .iter()
            .chain(self.late.get().into_iter().flat_map(|late| &late.engines))
    }

    /// Whether an engine failed in a way that can pass, and that was some time
    /// ago. The watch itself asks an engine that it follows.
    pub(super) fn failure_is_old(&self, followed: &[Arc<Followed>]) -> bool {
        let Some(late) = self.late.get() else {
            return false;
        };
        let age = late.ended.elapsed();
        let is_followed = |one: &FoundEngine| followed.iter().any(|old| one.fails_at(old.engine()));
        let mut old = late.failing.iter().filter(|one| age >= one.kept);
        old.any(|one| !is_followed(&one.engine))
    }

    /// Waits until this search asks no engine any more.
    pub(super) async fn settled(&self) {
        self.late.wait().await;
    }
}

/// The searches of this daemon that each engine answered.
pub(super) type Answered = watch::Sender<Answers>;

/// Who hears of an engine that a search finds.
pub(super) struct Heard {
    /// The pages. They hear of a late engine only.
    pub(super) known: watch::Sender<Known>,
    pub(super) answered: Answered,
    pub(super) failures: Failures,
}

impl Heard {
    fn found(&self, engines: &[FoundEngine]) {
        let ids = engines.iter().filter_map(id_of);
        self.answered.send_modify(|answered| {
            for id in ids {
                *answered.entry(id).or_default() += 1;
            }
        });
    }

    fn found_late(&self, engines: &[FoundEngine]) {
        self.found(engines);
        self.known.send_modify(|known| {
            for engine in engines {
                known.change(id_of(engine));
            }
        });
    }
}

fn id_of(engine: &FoundEngine) -> Option<String> {
    engine.answered()?.1.id.clone()
}

/// Why a search runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    /// A page opened the view or asked for it.
    Page,
    /// The last one is old and a page still shows the engines.
    Age,
}

/// One search, with a log line for each address it tried. A late engine is told
/// to `heard` when it answers.
pub(super) async fn run(
    search: EngineSearch,
    cause: Cause,
    heard: Heard,
) -> anyhow::Result<Arc<Engines>> {
    let found = search.run().await?;
    log_tried(&found.tried, cause);
    heard.found(&found.engines);
    let in_time = found.engines;
    let late = match found.late {
        Some(_) => SetOnce::new(),
        None => SetOnce::new_with(Some(Late::now(&in_time, Vec::new(), &heard.failures))),
    };
    let engines = Arc::new(Engines { in_time, late });
    if let Some(late) = found.late {
        tokio::spawn(add(late, cause, Arc::clone(&engines), heard));
    }
    Ok(engines)
}

async fn add(late: LateEngine, cause: Cause, engines: Arc<Engines>, heard: Heard) {
    let found = late.answer().await;
    log_tried(&found.tried, cause);
    // The pages and the shells that hear of the engine then find it.
    let settled = Late::now(&engines.in_time, found.engines.clone(), &heard.failures);
    if engines.late.set(settled).is_ok() {
        heard.found_late(&found.engines);
    }
}

fn log_tried(tried: &[TriedAddress], cause: Cause) {
    for tried in tried {
        let (address, state, code) = (&tried.address, tried.state, &tried.code);
        match cause {
            Cause::Page => {
                tracing::info!(address, ?state, ?code, "looked for a container engine");
            }
            // Once a minute while a page is open.
            Cause::Age => {
                tracing::debug!(address, ?state, ?code, "looked for a container engine");
            }
        }
    }
}
