//! What one search found (ADR-0105 D5), and the engine that answers after it.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use ralphy_containers::{EngineSearch, FoundEngine, LateEngine, TriedAddress};
use tokio::sync::watch;

use super::feed::Known;

#[derive(Debug)]
pub(super) struct Engines {
    in_time: Vec<FoundEngine>,
    /// Empty until the engine that was still asked has answered or failed.
    late: OnceLock<Vec<FoundEngine>>,
}

impl Engines {
    pub(super) fn iter(&self) -> impl Iterator<Item = &FoundEngine> {
        self.in_time
            .iter()
            .chain(self.late.get().into_iter().flatten())
    }
}

/// The IDs of the engines that answered in the life of this daemon.
pub(super) type Answered = watch::Sender<BTreeSet<String>>;

/// Who hears of an engine that a search finds.
pub(super) struct Heard {
    /// The pages. They hear of a late engine only.
    pub(super) known: watch::Sender<Known>,
    pub(super) answered: Answered,
}

impl Heard {
    fn found(&self, engines: &[FoundEngine]) {
        let ids = engines.iter().filter_map(id_of);
        self.answered.send_if_modified(|answered| {
            let before = answered.len();
            answered.extend(ids);
            answered.len() != before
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
    let engines = Arc::new(Engines {
        in_time: found.engines,
        late: OnceLock::new(),
    });
    if let Some(late) = found.late {
        tokio::spawn(add(late, cause, Arc::clone(&engines), heard));
    }
    Ok(engines)
}

async fn add(late: LateEngine, cause: Cause, engines: Arc<Engines>, heard: Heard) {
    let found = late.answer().await;
    log_tried(&found.tried, cause);
    heard.found_late(engines.late.get_or_init(|| found.engines));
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
