//! The container engines of this machine, as the daemon keeps them (ADR-0105
//! D5, D8, D22). Nothing here runs until a caller reads.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::join_all;
use ralphy_containers::{EngineAnswer, EngineSearch, FoundEngine};

use crate::single_flight::SingleFlight;

mod feed;
mod reader;
mod setting;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use feed::EngineLoad;
use feed::Feed;
pub(crate) use feed::{EngineId, Load, News, Subscription};
pub(crate) use setting::set_enabled;
use setting::Setting;

/// How long the found engines are used before the next read searches again.
const SEARCH_KEPT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub(crate) struct Containers {
    setting: Setting,
    search: EngineSearch,
    /// The last search, shared by the reads that come at the same time.
    found: SingleFlight<(), Arc<[FoundEngine]>>,
    /// What the pages that show the engines hear.
    feed: Feed,
}

/// Which search a read uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Search {
    /// The last one, while it is younger than [`SEARCH_KEPT`].
    Kept,
    /// One made now; a search that already runs is shared.
    New,
}

/// What a read of this daemon gives.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "state", content = "engines", rename_all = "lowercase")]
pub(crate) enum View {
    On(Vec<EngineAnswer>),
    /// The operator turned the view off: no engine was called.
    Off([EngineAnswer; 0]),
}

impl Containers {
    /// The engines that `search` finds, for the daemon whose store is `store`.
    pub(crate) fn new(store: &Path, search: EngineSearch) -> Arc<Self> {
        Arc::new(Self {
            setting: Setting::beside(store),
            search,
            found: SingleFlight::new(SEARCH_KEPT),
            feed: Feed::default(),
        })
    }

    /// Whether the view is on, with no engine: no search and no engine call.
    pub(crate) fn switch(&self) -> View {
        if self.enabled() {
            View::On(Vec::new())
        } else {
            View::Off([])
        }
    }

    fn enabled(&self) -> bool {
        let on = self.setting.enabled();
        if !on {
            // The clients of the last search hold connections.
            self.found.forget(&());
        }
        on
    }

    /// The engines of the last search, or of one made now.
    async fn engines(&self) -> anyhow::Result<Arc<[FoundEngine]>> {
        let search = self.search.clone();
        Ok(self.found.get((), || run(search)).await?)
    }

    /// Every engine of this machine with its containers now, or its reason.
    pub(crate) async fn read(&self, which: Search) -> anyhow::Result<View> {
        if !self.enabled() {
            return Ok(View::Off([]));
        }
        if which == Search::New {
            self.found.forget_kept(&());
        }
        let found = self.engines().await?;
        let answers = found.iter().map(FoundEngine::read);
        Ok(View::On(join_all(answers).await))
    }
}

/// One search, with a log line for each address it tried.
async fn run(search: EngineSearch) -> anyhow::Result<Arc<[FoundEngine]>> {
    let found = search.run().await?;
    for tried in &found.tried {
        let (address, state) = (&tried.address, tried.state);
        tracing::info!(address, ?state, "looked for a container engine");
    }
    Ok(found.engines.into())
}
