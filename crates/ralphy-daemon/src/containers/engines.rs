//! What one search found (ADR-0105 D5), and the engine that answers after it.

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

/// One search, with a log line for each address it tried. A late engine is told
/// to the pages through `known`.
pub(super) async fn run(
    search: EngineSearch,
    known: watch::Sender<Known>,
) -> anyhow::Result<Arc<Engines>> {
    let found = search.run().await?;
    log_tried(&found.tried);
    let engines = Arc::new(Engines {
        in_time: found.engines,
        late: OnceLock::new(),
    });
    if let Some(late) = found.late {
        tokio::spawn(add(late, Arc::clone(&engines), known));
    }
    Ok(engines)
}

async fn add(late: LateEngine, engines: Arc<Engines>, known: watch::Sender<Known>) {
    let found = late.answer().await;
    log_tried(&found.tried);
    let late = engines.late.get_or_init(|| found.engines);
    known.send_modify(|known| {
        for engine in late {
            let id = engine.answered().and_then(|(_, facts)| facts.id.clone());
            known.change(id);
        }
    });
}

fn log_tried(tried: &[TriedAddress]) {
    for tried in tried {
        let (address, state, code) = (&tried.address, tried.state, &tried.code);
        tracing::info!(address, ?state, ?code, "looked for a container engine");
    }
}
