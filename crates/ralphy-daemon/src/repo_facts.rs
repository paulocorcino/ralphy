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

/// Ends the kept facts of repo `id`: its HEAD or its files changed.
pub(crate) fn forget_repo(flight: &RepoFactsFlight, id: &str) {
    flight.forget(&id.to_owned());
}

/// Ends the kept facts of every repo: the registry changed.
pub(crate) fn forget_all(flight: &RepoFactsFlight) {
    flight.forget_all();
}

/// A flight that keeps its reads for good, holding one read of repo `id`.
#[cfg(test)]
pub(crate) async fn flight_keeping_a_read_of(id: &str) -> Arc<RepoFactsFlight> {
    let flight = Arc::new(SingleFlight::new(Duration::from_secs(600)));
    read_again_of(&flight, id).await;
    flight
}

/// Asks `flight` for repo `id`; a read is started only when none is kept.
#[cfg(test)]
pub(crate) async fn read_again_of(flight: &RepoFactsFlight, id: &str) {
    let facts = RepoFacts {
        head: Head::Branch {
            name: "main".to_owned(),
        },
        dirty: false,
        remote: None,
    };
    let kept = flight.get(id.to_owned(), || async { Ok(Arc::new(facts)) });
    kept.await.expect("the test read cannot fail");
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
    let read = flight
        .get(id.clone(), move || read_off_the_reactor(path))
        .await;
    let Ok(facts) = read else {
        // The git error names the repo path, which is the operator's content.
        tracing::debug!(repo = %id, "no git facts for repo");
        return (id, None);
    };
    (id, Some(facts))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A store of repos `a` and `b`, each a temp git repo; the test's own git is not counted.
    fn two_repos(dir: &Path) -> RegistryStore {
        let mut store = RegistryStore::default();
        for name in ["a", "b"] {
            let path = dir.join(name);
            std::fs::create_dir_all(&path).unwrap();
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&path)
                .args(["init", "-q", "-b", "main"])
                .status()
                .expect("git runs");
            assert!(status.success(), "git init failed in the test setup");
            store.upsert(&format!("owner/{name}"), &path.to_string_lossy());
        }
        store
    }

    /// The git children one `read_all` of the whole store starts.
    async fn git_of_a_read(flight: &RepoFactsFlight, store: &RegistryStore) -> u64 {
        let before = ralphy_git_read::spawned();
        read_all(flight, store).await;
        ralphy_git_read::spawned() - before
    }

    #[tokio::test]
    async fn a_head_dirty_nudge_makes_the_next_repos_read_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let store = two_repos(dir.path());
        let flight = new_flight();
        let both = git_of_a_read(&flight, &store).await;
        assert!(both > 0 && both % 2 == 0, "a first read reads both repos");
        assert_eq!(
            git_of_a_read(&flight, &store).await,
            0,
            "kept inside the ttl"
        );

        forget_repo(&flight, "owner/a");
        assert_eq!(
            git_of_a_read(&flight, &store).await,
            both / 2,
            "only repo a"
        );
    }

    #[tokio::test]
    async fn a_registry_change_makes_the_next_repos_read_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let store = two_repos(dir.path());
        let flight = new_flight();
        let both = git_of_a_read(&flight, &store).await;
        assert_eq!(
            git_of_a_read(&flight, &store).await,
            0,
            "kept inside the ttl"
        );

        forget_all(&flight);
        assert_eq!(git_of_a_read(&flight, &store).await, both, "every repo");
    }
}
