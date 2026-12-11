//! The git facts of a registered repo, read once for every caller (#1261):
//! `/api/repos` reads them, and `/api/fleet` takes the branch of a read kept or
//! in flight, so it never runs git itself.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use futures_util::stream::{self, StreamExt};
use ralphy_git_read::Head;

use crate::registry::{RegistryStore, READ_THREADS};
use crate::single_flight::SingleFlight;

/// How long a read of the facts serves later callers.
pub(crate) const REPO_FACTS_TTL: Duration = Duration::from_secs(5);

/// What git says of one repo: its HEAD, whether its working tree has changes,
/// and its `origin` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepoFacts {
    pub(crate) head: Head,
    pub(crate) dirty: bool,
    pub(crate) remote: Option<String>,
}

/// The reads of the facts, keyed by repo id, shared by the routes of one router.
pub(crate) type RepoFactsFlight = SingleFlight<String, Arc<RepoFacts>>;

pub(crate) fn new_flight() -> Arc<RepoFactsFlight> {
    Arc::new(SingleFlight::new(REPO_FACTS_TTL))
}

/// The facts of every repo in `store`, by repo id; a repo git cannot read has none.
pub(crate) async fn read_all(
    flight: &RepoFactsFlight,
    store: &RegistryStore,
) -> HashMap<String, Arc<RepoFacts>> {
    let reads: Vec<_> = store
        .repos
        .iter()
        .map(|(id, entry)| read_shared(flight, id.clone(), entry.path.clone()))
        .collect();
    let read: Vec<_> = stream::iter(reads)
        .buffer_unordered(READ_THREADS)
        .collect()
        .await;
    read.into_iter()
        .filter_map(|(id, facts)| Some((id, facts?)))
        .collect()
}

/// The branch of every repo in `store` whose facts are kept or being read.
/// Starts no read: a repo nobody has read yet has no branch here.
pub(crate) async fn known_branches(
    flight: &RepoFactsFlight,
    store: &RegistryStore,
) -> BTreeMap<String, String> {
    let mut branches = BTreeMap::new();
    for id in store.repos.keys() {
        let Some(facts) = flight.get_if_read(id).await else {
            continue;
        };
        if let Head::Branch { name } = &facts.head {
            branches.insert(id.clone(), name.clone());
        }
    }
    branches
}

/// The facts of repo `id` at `path`: kept, being read, or read now.
async fn read_shared(
    flight: &RepoFactsFlight,
    id: String,
    path: String,
) -> (String, Option<Arc<RepoFacts>>) {
    match flight
        .get(id.clone(), move || read_off_the_reactor(path))
        .await
    {
        Ok(facts) => (id, Some(facts)),
        Err(e) => {
            tracing::debug!(repo = %id, error = %e, "no git facts for repo");
            (id, None)
        }
    }
}

async fn read_off_the_reactor(path: String) -> anyhow::Result<Arc<RepoFacts>> {
    let facts = tokio::task::spawn_blocking(move || read(Path::new(&path)))
        .await
        .context("the git read of a repo stopped")??;
    Ok(Arc::new(facts))
}

/// Reads HEAD, the change state and `origin` of the repo at `path`. Spawns git.
fn read(path: &Path) -> anyhow::Result<RepoFacts> {
    Ok(RepoFacts {
        head: ralphy_git_read::head(path)?,
        dirty: ralphy_git_read::dirty(path)?,
        remote: ralphy_git_read::origin_url(path),
    })
}
