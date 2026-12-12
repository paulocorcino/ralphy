//! The git facts of a registered repo, read once for every caller (#1261):
//! `/api/repos` reads them, and `/api/fleet` takes the branch of a read kept or
//! in flight, so it never runs git itself. A read not done inside
//! [`REPO_READ_BUDGET`] answers with the last facts, and `repos.dirty` follows
//! when it ends (#1267).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::Context;
use futures_util::future::join_all;
use ralphy_git_read::Head;
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::registry::RegistryStore;
use crate::routes::Push;
use crate::single_flight::{FlightError, SingleFlight};

/// How long a read of the facts serves later callers.
pub(crate) const REPO_FACTS_TTL: Duration = Duration::from_secs(5);

/// How long `/api/repos` waits for the git reads before it answers without them.
pub(crate) const REPO_READ_BUDGET: Duration = Duration::from_millis(700);

/// What git says of one repo: its HEAD, whether its working tree has changes,
/// its `origin` URL, and when the read ended (RFC 3339, UTC).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepoFacts {
    pub(crate) head: Head,
    pub(crate) dirty: bool,
    pub(crate) remote: Option<String>,
    pub(crate) read_at: String,
}

/// The facts of one repo as `/api/repos` serves them.
#[derive(Debug, Clone)]
pub(crate) struct RepoRead {
    /// The facts of this read, or the last ones when the read is late.
    pub(crate) facts: Option<Arc<RepoFacts>>,
    /// `false` when the read did not end inside the budget.
    pub(crate) current: bool,
}

/// The reads of the facts, keyed by repo id, shared by the routes of one router,
/// with the last facts of each repo and the repos whose late read is awaited.
#[derive(Debug)]
pub(crate) struct RepoFactsFlight {
    flight: SingleFlight<String, Arc<RepoFacts>>,
    last: Mutex<HashMap<String, Arc<RepoFacts>>>,
    late: Mutex<HashSet<String>>,
}

type ReadTask = JoinHandle<Result<Arc<RepoFacts>, FlightError>>;

impl RepoFactsFlight {
    fn with_ttl(ttl: Duration) -> Self {
        Self {
            flight: SingleFlight::new(ttl),
            last: Mutex::default(),
            late: Mutex::default(),
        }
    }

    /// How many reads this flight has started.
    #[cfg_attr(not(test), expect(dead_code, reason = "only the tests count reads"))]
    pub(crate) fn reads_started(&self) -> u64 {
        self.flight.reads_started()
    }

    fn last_of(&self, id: &str) -> Option<Arc<RepoFacts>> {
        lock(&self.last).get(id).cloned()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn new_flight() -> Arc<RepoFactsFlight> {
    Arc::new(RepoFactsFlight::with_ttl(REPO_FACTS_TTL))
}

/// The facts of every repo in `store`, by repo id; a repo git cannot read has
/// none. A repo whose read is not done inside [`REPO_READ_BUDGET`] comes back
/// not current, and one `repos.dirty` goes on `pushes` when its read ends.
pub(crate) async fn read_all(
    flight: &Arc<RepoFactsFlight>,
    store: &RegistryStore,
    pushes: &broadcast::Sender<Push>,
) -> HashMap<String, RepoRead> {
    let deadline = tokio::time::Instant::now() + REPO_READ_BUDGET;
    let reads = store.repos.iter().map(|(id, entry)| {
        let task = start_read(flight, id.clone(), entry.path.clone());
        read_by(flight, id.clone(), task, deadline, pushes)
    });
    join_all(reads).await.into_iter().collect()
}

/// Ends the kept facts of repo `id`: its HEAD or its files changed.
pub(crate) fn forget_repo(flight: &RepoFactsFlight, id: &str) {
    flight.flight.forget(&id.to_owned());
}

/// Ends the kept facts of every repo: the registry changed.
pub(crate) fn forget_all(flight: &RepoFactsFlight) {
    flight.flight.forget_all();
}

/// A flight that keeps its reads for good, holding one read of repo `id`.
#[cfg(test)]
pub(crate) async fn flight_keeping_a_read_of(id: &str) -> Arc<RepoFactsFlight> {
    let flight = Arc::new(RepoFactsFlight::with_ttl(Duration::from_secs(600)));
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
        read_at: jiff::Timestamp::now().to_string(),
    };
    let kept = flight
        .flight
        .get(id.to_owned(), || async { Ok(Arc::new(facts)) });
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
        let Some(facts) = flight.flight.get_if_read(id).await else {
            continue;
        };
        if let Head::Branch { name } = &facts.head {
            branches.insert(id.clone(), name.clone());
        }
    }
    branches
}

/// The read of repo `id` at `path` as its own task: kept, being read, or read now.
fn start_read(flight: &Arc<RepoFactsFlight>, id: String, path: String) -> ReadTask {
    let flight = Arc::clone(flight);
    tokio::spawn(async move {
        let remember = Arc::clone(&flight);
        let key = id.clone();
        let read = flight.flight.get(id, move || async move {
            let facts = read_off_the_reactor(path).await?;
            lock(&remember.last).insert(key, Arc::clone(&facts));
            Ok(facts)
        });
        read.await
    })
}

/// The facts of `task` when it ends before `deadline`; else the last facts,
/// not current, and a wait for the late end.
async fn read_by(
    flight: &Arc<RepoFactsFlight>,
    id: String,
    mut task: ReadTask,
    deadline: tokio::time::Instant,
    pushes: &broadcast::Sender<Push>,
) -> (String, RepoRead) {
    let Ok(ended) = tokio::time::timeout_at(deadline, &mut task).await else {
        let facts = flight.last_of(&id);
        push_when_late_read_ends(flight, id.clone(), task, pushes);
        return (
            id,
            RepoRead {
                facts,
                current: false,
            },
        );
    };
    let facts = ended.ok().and_then(Result::ok);
    if facts.is_none() {
        // The git error names the repo path, which is the operator's content.
        tracing::debug!(repo = %id, "no git facts for repo");
    }
    (
        id,
        RepoRead {
            facts,
            current: true,
        },
    )
}

/// Pushes `repos.dirty` once when the late read `task` of repo `id` ends; a
/// second late caller of the same read adds no push.
fn push_when_late_read_ends(
    flight: &Arc<RepoFactsFlight>,
    id: String,
    task: ReadTask,
    pushes: &broadcast::Sender<Push>,
) {
    if !lock(&flight.late).insert(id.clone()) {
        return;
    }
    let (flight, pushes) = (Arc::clone(flight), pushes.clone());
    tokio::spawn(async move {
        if !matches!(task.await, Ok(Ok(_))) {
            tracing::debug!(repo = %id, "a late git read of a repo failed");
        }
        lock(&flight.late).remove(&id);
        crate::routes::push(&pushes, Push::Repos);
    });
}

async fn read_off_the_reactor(path: String) -> anyhow::Result<Arc<RepoFacts>> {
    let facts = tokio::task::spawn_blocking(move || read(Path::new(&path)))
        .await
        .context("the git read of a repo stopped")??;
    Ok(Arc::new(facts))
}

/// Reads HEAD, the change state and `origin` of the repo at `path`. Spawns git.
fn read(path: &Path) -> anyhow::Result<RepoFacts> {
    #[cfg(test)]
    held::wait_if_held(path);
    Ok(RepoFacts {
        head: ralphy_git_read::head(path)?,
        dirty: ralphy_git_read::dirty(path)?,
        remote: ralphy_git_read::origin_url(path),
        read_at: jiff::Timestamp::now().to_string(),
    })
}

/// The reader seam of the tests: a read of a held path waits until its hold ends.
#[cfg(test)]
pub(crate) mod held {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::sync::{Mutex, PoisonError};

    static HELD: Mutex<Option<HashMap<PathBuf, mpsc::Receiver<()>>>> = Mutex::new(None);

    /// Holds the next read of `path` until the returned sender sends or drops.
    pub(crate) fn hold(path: &Path) -> mpsc::Sender<()> {
        let (release, wait) = mpsc::channel();
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        held.get_or_insert_with(HashMap::new)
            .insert(path.to_path_buf(), wait);
        release
    }

    pub(super) fn wait_if_held(path: &Path) {
        let wait = HELD
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            .and_then(|held| held.remove(path));
        if let Some(wait) = wait {
            // A dropped sender ends the hold as a sent one does.
            if wait.recv().is_err() {}
        }
    }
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
    async fn git_of_a_read(flight: &Arc<RepoFactsFlight>, store: &RegistryStore) -> u64 {
        let before = ralphy_git_read::spawned();
        read_all(flight, store, &broadcast::channel(1).0).await;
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
