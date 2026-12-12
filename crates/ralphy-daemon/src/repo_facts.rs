//! The git facts of a registered repo, read once for every caller (#1261):
//! `/api/repos` reads them, and `/api/fleet` takes the branch of a read kept or
//! in flight, so it never runs git itself. A read not done inside
//! [`REPO_READ_BUDGET`] answers with the last facts, and `repos.dirty` follows
//! when it ends (#1267). A repo whose average read passes [`EXPENSIVE_READ`] is
//! read by the slow refresh only, and served from its last read.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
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

/// A repo whose average git read takes longer is read in the background only.
pub const EXPENSIVE_READ: Duration = Duration::from_millis(250);

/// How often the background refresh reads an expensive repo.
pub const SLOW_REFRESH: Duration = Duration::from_secs(60);

/// The cost of reading one repo: the moving average of its reads, in
/// milliseconds, and when its last read ended.
#[derive(Debug, Clone, Copy)]
struct ReadCost {
    average_ms: u32,
    read_at: tokio::time::Instant,
}

/// The newest read weighs 3 tenths of the average.
fn moving_average(old_ms: u32, newest_ms: u32) -> u32 {
    let tenths = u64::from(old_ms) * 7 + u64::from(newest_ms) * 3;
    u32::try_from(tenths / 10).unwrap_or(u32::MAX)
}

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
    /// The moving average of the repo's reads, in milliseconds.
    pub(crate) read_ms: Option<u32>,
}

/// The reads of the facts, keyed by repo id, shared by the routes of one router,
/// with the last facts of each repo and the repos whose late read is awaited.
#[derive(Debug)]
pub(crate) struct RepoFactsFlight {
    flight: SingleFlight<String, Arc<RepoFacts>>,
    last: Mutex<HashMap<String, Arc<RepoFacts>>>,
    late: Mutex<HashSet<String>>,
    cost: Mutex<HashMap<String, ReadCost>>,
}

type ReadTask = JoinHandle<Result<Arc<RepoFacts>, FlightError>>;

impl RepoFactsFlight {
    fn with_ttl(ttl: Duration) -> Self {
        Self {
            flight: SingleFlight::new(ttl),
            last: Mutex::default(),
            late: Mutex::default(),
            cost: Mutex::default(),
        }
    }

    fn record_cost(&self, id: &str, took: Duration) {
        let newest_ms = u32::try_from(took.as_millis()).unwrap_or(u32::MAX);
        let mut cost = lock(&self.cost);
        let average_ms = cost
            .get(id)
            .map_or(newest_ms, |old| moving_average(old.average_ms, newest_ms));
        let read_at = tokio::time::Instant::now();
        cost.insert(
            id.to_owned(),
            ReadCost {
                average_ms,
                read_at,
            },
        );
    }

    fn read_ms(&self, id: &str) -> Option<u32> {
        lock(&self.cost).get(id).map(|c| c.average_ms)
    }

    fn is_expensive(&self, id: &str) -> bool {
        self.read_ms(id)
            .is_some_and(|ms| u128::from(ms) > EXPENSIVE_READ.as_millis())
    }

    /// The row of an expensive repo from its last read; `None` for a repo
    /// read on the request path.
    fn served_from_last_read(&self, id: &str) -> Option<RepoRead> {
        if !self.is_expensive(id) {
            return None;
        }
        let facts = self.last_of(id)?;
        let cost = *lock(&self.cost).get(id)?;
        Some(RepoRead {
            facts: Some(facts),
            current: cost.read_at.elapsed() < REPO_FACTS_TTL,
            read_ms: Some(cost.average_ms),
        })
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
    let reads = store.repos.iter().map(|(id, entry)| async move {
        if let Some(served) = flight.served_from_last_read(id) {
            return (id.clone(), served);
        }
        let task = start_read(flight, id.clone(), entry.path.clone());
        read_by(flight, id.clone(), task, deadline, pushes).await
    });
    join_all(reads).await.into_iter().collect()
}

/// Reads every expensive repo of the registry at `registry_path` once per
/// [`SLOW_REFRESH`], and pushes `repos.dirty` after each round that read one.
/// Ends with the flight or at shutdown.
pub(crate) async fn refresh_expensive_repos(
    flight: Weak<RepoFactsFlight>,
    registry_path: PathBuf,
    pushes: broadcast::Sender<Push>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(SLOW_REFRESH) => {}
            _ = shutdown.changed() => return,
        }
        let Some(flight) = flight.upgrade() else {
            return;
        };
        if refresh_once(&flight, &registry_path).await {
            crate::routes::push(&pushes, Push::Repos);
        }
    }
}

/// Reads the expensive repos again; `false` when there is none.
async fn refresh_once(flight: &Arc<RepoFactsFlight>, registry_path: &Path) -> bool {
    let store = match crate::registry::load_from(registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::debug!(error = %format!("{e:#}"), "the slow refresh read no registry");
            return false;
        }
    };
    let reads: Vec<ReadTask> = store
        .repos
        .iter()
        .filter(|(id, _)| flight.is_expensive(id))
        .map(|(id, entry)| {
            forget_repo(flight, id);
            start_read(flight, id.clone(), entry.path.clone())
        })
        .collect();
    if reads.is_empty() {
        return false;
    }
    for read in join_all(reads).await {
        if !matches!(read, Ok(Ok(_))) {
            tracing::debug!("a slow refresh of a repo failed");
        }
    }
    true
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
    let facts = facts_on_main();
    let kept = flight
        .flight
        .get(id.to_owned(), || async { Ok(Arc::new(facts)) });
    kept.await.expect("the test read cannot fail");
}

/// The facts of a clean repo on `main`, read now.
#[cfg(test)]
fn facts_on_main() -> RepoFacts {
    RepoFacts {
        head: Head::Branch {
            name: "main".to_owned(),
        },
        dirty: false,
        remote: None,
        read_at: jiff::Timestamp::now().to_string(),
    }
}

/// Gives repo `id` a last read on `main`, ended now, with an average of `average_ms`.
#[cfg(test)]
pub(crate) fn seed_a_read_of(flight: &RepoFactsFlight, id: &str, average_ms: u32) {
    let facts = facts_on_main();
    lock(&flight.last).insert(id.to_owned(), Arc::new(facts));
    let read_at = tokio::time::Instant::now();
    lock(&flight.cost).insert(
        id.to_owned(),
        ReadCost {
            average_ms,
            read_at,
        },
    );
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
            let started = std::time::Instant::now();
            #[cfg(test)]
            let fixed_cost = held::fixed_cost(Path::new(&path));
            let facts = read_off_the_reactor(path).await;
            let took = started.elapsed();
            #[cfg(test)]
            let took = fixed_cost.unwrap_or(took);
            remember.record_cost(&key, took);
            let facts = facts?;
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
        let (facts, read_ms) = (flight.last_of(&id), flight.read_ms(&id));
        push_when_late_read_ends(flight, id.clone(), task, pushes);
        return (
            id,
            RepoRead {
                facts,
                current: false,
                read_ms,
            },
        );
    };
    let facts = ended.ok().and_then(Result::ok);
    if facts.is_none() {
        // The git error names the repo path, which is the operator's content.
        tracing::debug!(repo = %id, "no git facts for repo");
    }
    let read_ms = flight.read_ms(&id);
    (
        id,
        RepoRead {
            facts,
            current: true,
            read_ms,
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
    static COST: Mutex<Option<HashMap<PathBuf, std::time::Duration>>> = Mutex::new(None);

    /// Every read of `path` counts as taking `took`, whatever the machine's load.
    pub(crate) fn fix_cost(path: &Path, took: std::time::Duration) {
        let mut cost = COST.lock().unwrap_or_else(PoisonError::into_inner);
        cost.get_or_insert_with(HashMap::new)
            .insert(path.to_path_buf(), took);
    }

    pub(super) fn fixed_cost(path: &Path) -> Option<std::time::Duration> {
        let cost = COST.lock().unwrap_or_else(PoisonError::into_inner);
        cost.as_ref().and_then(|c| c.get(path).copied())
    }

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
mod tests;
