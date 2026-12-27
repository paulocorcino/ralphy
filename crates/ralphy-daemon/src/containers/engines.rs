//! What one search found (ADR-0105 D5), and the engine that answers after it.

use std::sync::Arc;

use ralphy_containers::{EngineSearch, FoundEngine, LateEngine, TriedAddress};
use tokio::sync::{watch, SetOnce};
use tokio::time::Instant;

use super::feed::Known;
use super::followed::Followed;
use super::FAILURE_KEPT;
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
    /// When the search asked no engine any more.
    ended: Instant,
}

impl Late {
    fn now(engines: Vec<FoundEngine>) -> Self {
        let ended = Instant::now();
        Self { engines, ended }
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
        let ended = self.late.get().map(|late| late.ended);
        let is_followed = |one: &FoundEngine| followed.iter().any(|old| one.fails_at(old.engine()));
        let can_pass = |one: &FoundEngine| one.failure_can_pass() && !is_followed(one);
        ended.is_some_and(|ended| ended.elapsed() >= FAILURE_KEPT) && self.iter().any(can_pass)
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
    let late = match found.late {
        Some(_) => SetOnce::new(),
        None => SetOnce::new_with(Some(Late::now(Vec::new()))),
    };
    let in_time = found.engines;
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
    let settled = Late::now(found.engines.clone());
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
