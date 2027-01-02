//! The container engines of this machine, as the daemon keeps them (ADR-0105
//! D5, D8, D22). Nothing here runs until a caller reads.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::join_all;
use ralphy_containers::{EngineAnswer, EngineSearch, TunnelMarker};

use crate::peer::subscription::StorePeers;
use crate::single_flight::SingleFlight;

mod ending;
mod engines;
mod failures;
mod feed;
mod fleet;
mod followed;
mod ids;
mod objects;
mod one;
mod operate;
mod origin;
mod pull;
mod reader;
mod removal;
mod removals;
mod said;
mod setting;
mod shell;
#[cfg(test)]
mod tests;
mod values;

pub(crate) use ending::Ending;
use engines::{Answered, Cause, Engines, Heard};
use failures::Failures;
#[cfg(test)]
pub(crate) use feed::EngineLoad;
use feed::Feed;
use feed::Subscription;
pub(crate) use feed::{EngineId, Load, News};
pub(crate) use fleet::{PageFeed, PeerNews, Told};
pub(crate) use ids::{EngineKey, ObjectId};
pub(crate) use objects::ListKind;
pub(crate) use one::{LogEnd, OneRead};
pub(crate) use operate::{NotDone, Why};
pub(crate) use removal::confirmed;
pub use removal::TargetKind;
use removals::EngineView;
pub(crate) use said::with_engine_text;
pub(crate) use setting::set_enabled;
use setting::Setting;
pub(crate) use shell::NoShell;

/// How long the found engines are used before the next read, or the watch of an
/// open page, searches again. It is shorter after a failure that can pass, as that
/// of a busy engine: [`failures`].
const SEARCH_KEPT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub(crate) struct Containers {
    setting: Setting,
    search: EngineSearch,
    /// The last search, shared by the reads that come at the same time.
    found: SingleFlight<(), Arc<Engines>>,
    failures: Failures,
    /// Whether the tunnels of dead daemons were ended.
    swept: AtomicBool,
    /// What the pages that show the engines hear.
    feed: Feed,
    names: operate::Names,
    answered: Answered,
    /// The peers whose containers a page shows too.
    peers: Option<StorePeers>,
    /// The last read of each of these peers.
    peer_reads: fleet::PeerReads,
    ending: Ending,
    removals: removals::Removals,
}

/// Which search a read uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Search {
    /// The last one, while it is younger than [`SEARCH_KEPT`] or while a page
    /// shows the engines: the watch renews it then.
    Kept,
    /// One made now; a search that already runs is shared.
    New,
}

/// What a read of this daemon gives.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "state", content = "engines", rename_all = "lowercase")]
pub(crate) enum View {
    On(Vec<EngineView>),
    /// The operator turned the view off: no engine was called.
    Off([EngineView; 0]),
}

/// The search of the daemon that starts now. Its engine tunnels carry an ID that
/// no other life of a daemon has (ADR-0105 D4).
pub(crate) fn of_this_machine() -> EngineSearch {
    let marker = TunnelMarker::new(ulid::Ulid::new().to_string());
    EngineSearch::this_machine(marker)
}

impl Containers {
    /// [`Containers::with_peers`] of a daemon with no peer.
    #[cfg(test)]
    pub(crate) fn new(store: &Path, search: EngineSearch) -> Arc<Self> {
        Self::with_peers(store, search, None, Ending::never())
    }

    /// The engines that `search` finds, for the daemon whose store is `store`. A
    /// page also hears of those of `peers`.
    pub(crate) fn with_peers(
        store: &Path,
        search: EngineSearch,
        peers: Option<StorePeers>,
        ending: Ending,
    ) -> Arc<Self> {
        Arc::new(Self {
            setting: Setting::beside(store),
            search,
            found: SingleFlight::new(SEARCH_KEPT),
            failures: Failures::default(),
            swept: AtomicBool::new(false),
            feed: Feed::default(),
            names: operate::Names::default(),
            answered: Answered::default(),
            peers,
            peer_reads: fleet::PeerReads::default(),
            ending,
            removals: removals::Removals::default(),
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
    async fn engines(&self, cause: Cause) -> anyhow::Result<Arc<Engines>> {
        if !self.swept.swap(true, Ordering::Relaxed) {
            tokio::spawn(sweep(self.search.clone()));
        }
        let search = self.search.clone();
        let heard = Heard {
            known: self.feed.known(),
            answered: self.answered.clone(),
            failures: self.failures.clone(),
        };
        let search = || engines::run(search, cause, heard);
        let followed = self.followed();
        let is_old = |found: &Arc<Engines>| found.failure_is_old(&followed);
        self.found.forget_kept_if(&(), is_old);
        let found = self.found.get((), search).await?;
        if let Some(roll) = self.feed.roll() {
            roll.keep(Arc::clone(&found));
        }
        Ok(found)
    }

    async fn found_by(&self, which: Search) -> anyhow::Result<Arc<Engines>> {
        match which {
            Search::New => {
                self.failures.forget();
                self.found.forget_kept(&());
            }
            Search::Kept => {
                if let Some(found) = self.feed.roll().and_then(|roll| roll.found()) {
                    return Ok(found);
                }
            }
        }
        self.engines(Cause::Page).await
    }

    /// The engines that the watch of an open page follows.
    fn followed(&self) -> Vec<Arc<followed::Followed>> {
        let roll = self.feed.roll();
        roll.map_or_else(Vec::new, |roll| roll.followed())
    }

    /// Every engine of this machine with its containers now, or its reason.
    pub(crate) async fn read(&self, which: Search) -> anyhow::Result<View> {
        if !self.enabled() {
            return Ok(View::Off([]));
        }
        let answers = self.rows(which).await?.into_iter().map(followed::Row::read);
        let answers = join_all(answers).await;
        self.names.keep(&answers);
        Ok(self.view(answers))
    }

    fn view(&self, answers: Vec<EngineAnswer>) -> View {
        let answers = answers.into_iter();
        View::On(answers.map(|answer| self.removals.with(answer)).collect())
    }

    /// The engines of one read.
    async fn rows(&self, which: Search) -> anyhow::Result<Vec<followed::Row>> {
        let found = self.found_by(which).await?;
        Ok(followed::rows(&found, &self.followed()))
    }
}

/// Ends the engine tunnels that a dead daemon left in WSL containers.
async fn sweep(search: EngineSearch) {
    match search.end_old_tunnels().await {
        Ok(0) => {}
        Ok(ended) => tracing::info!(ended, "ended old engine tunnels"),
        Err(error) => {
            let error = format!("{:#}", anyhow::Error::new(error));
            tracing::warn!(error, "old engine tunnels were not ended");
        }
    }
}
