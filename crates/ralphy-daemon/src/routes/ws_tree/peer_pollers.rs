//! The peer tree pollers of the whole daemon: one long poll per peer project,
//! shared by every tree connection that watches it (#1262).
//!
//! A connection joins through its [`PeerWatcher`]. A poller's watch set is the
//! union of the dirs its watchers hold, each watcher gets every dir the peer
//! names (its connection pushes only the dirs it holds), and the last watcher
//! to leave stops the poller and closes its subscription on the peer.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::mpsc::UnboundedSender;

use super::{
    close_peer_tree_poller, spawn_peer_tree_poller, NudgeKey, PeerNudges, PeerTreePoller,
    PeerWatchSet, PolledRepo,
};
use crate::peer;

/// A peer project: the peer's daemon id and the slug the peer knows the repo by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Project {
    peer: String,
    slug: String,
}

/// What one watcher holds of a project: its dirs, and whether it holds the runs.
#[derive(Default)]
struct Hold {
    rels: BTreeSet<String>,
    runs: bool,
}

/// One running poller and the watchers that share it.
struct Polled {
    poller: PeerTreePoller,
    nudges: PeerNudges,
    holds: BTreeMap<NudgeKey, Hold>,
}

impl Polled {
    /// Set the poller's watch set to the union of what its watchers hold.
    fn sync_set(&self) {
        let rels = self
            .holds
            .values()
            .flat_map(|hold| hold.rels.iter().cloned())
            .collect();
        let runs = self.holds.values().any(|hold| hold.runs);
        self.poller.set.replace(rels, runs);
    }
}

/// The running peer tree pollers, one per peer project.
#[derive(Default)]
pub(crate) struct PeerPollers {
    polled: Mutex<BTreeMap<Project, Polled>>,
    next_watcher: AtomicU64,
}

impl PeerPollers {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<Project, Polled>> {
        self.polled.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new watcher, for one tree connection. `nudge_tx` gets the
    /// `(repo reference, dir)` of each dir a peer names.
    pub(crate) fn watcher(
        self: &Arc<Self>,
        nudge_tx: UnboundedSender<(String, String)>,
        daemon_id: Option<String>,
    ) -> PeerWatcher {
        PeerWatcher {
            pollers: Arc::clone(self),
            id: self.next_watcher.fetch_add(1, Ordering::Relaxed),
            nudge_tx,
            daemon_id,
            projects: BTreeMap::new(),
        }
    }

    /// Drop the hold of `key` on `project`. The last hold stops the poller.
    fn release(&self, project: &Project, key: &NudgeKey) {
        let mut polled = self.lock();
        let Some(entry) = polled.get_mut(project) else {
            return;
        };
        entry.holds.remove(key);
        entry.nudges.leave(key);
        if !entry.holds.is_empty() {
            entry.sync_set();
            return;
        }
        if let Some(gone) = polled.remove(project) {
            close_peer_tree_poller(gone.poller);
        }
    }
}

/// One dir a tree connection watches on a peer.
pub(crate) struct PeerDir<'a> {
    pub(crate) peer: &'a peer::PeerDescriptor,
    pub(crate) slug: &'a str,
    pub(crate) repo_ref: &'a str,
    pub(crate) rel: &'a str,
    pub(crate) runs: bool,
}

/// What one tree connection holds of the shared pollers. Dropping it releases
/// every hold.
pub(crate) struct PeerWatcher {
    pollers: Arc<PeerPollers>,
    id: u64,
    nudge_tx: UnboundedSender<(String, String)>,
    daemon_id: Option<String>,
    /// The repo reference the browser names each held peer repo by, and its
    /// project.
    projects: BTreeMap<String, Project>,
}

impl PeerWatcher {
    /// Whether this watcher holds a dir of the repo `repo_ref`.
    pub(crate) fn holds(&self, repo_ref: &str) -> bool {
        self.projects.contains_key(repo_ref)
    }

    fn key(&self, repo_ref: &str) -> NudgeKey {
        (self.id, repo_ref.to_owned())
    }

    /// Hold `dir`, starting the project's poller when no watcher has it yet.
    pub(crate) fn watch(&mut self, dir: &PeerDir<'_>) {
        let project = Project {
            peer: dir.peer.daemon_id.clone(),
            slug: dir.slug.to_owned(),
        };
        let key = self.key(dir.repo_ref);
        let mut polled = self.pollers.lock();
        // A poll task that ended on its own sends no more nudges: start anew.
        if polled
            .get(&project)
            .is_some_and(|p| p.poller.task.is_finished())
        {
            if let Some(dead) = polled.remove(&project) {
                close_peer_tree_poller(dead.poller);
            }
        }
        let entry = polled
            .entry(project.clone())
            .or_insert_with(|| start(dir, &key, &self.nudge_tx, self.daemon_id.as_deref()));
        entry.nudges.join(key.clone(), self.nudge_tx.clone());
        let hold = entry.holds.entry(key).or_default();
        hold.rels.insert(dir.rel.to_owned());
        hold.runs |= dir.runs;
        entry.poller.set.add(dir.rel, dir.runs);
        drop(polled);
        self.projects.insert(dir.repo_ref.to_owned(), project);
    }

    /// Release `rel` of `repo_ref`; `runs_held` says whether this watcher still
    /// holds the runs of the repo.
    pub(crate) fn unwatch(&mut self, repo_ref: &str, rel: &str, runs_held: bool) {
        let Some(project) = self.projects.get(repo_ref).cloned() else {
            return;
        };
        let key = self.key(repo_ref);
        if self.release_rel(&project, &key, rel, runs_held) {
            self.projects.remove(repo_ref);
            self.pollers.release(&project, &key);
        }
    }

    /// Drop `rel` from the hold of `key`. True when the hold has no dir left.
    fn release_rel(&self, project: &Project, key: &NudgeKey, rel: &str, runs_held: bool) -> bool {
        let mut polled = self.pollers.lock();
        let Some(entry) = polled.get_mut(project) else {
            return true;
        };
        let Some(hold) = entry.holds.get_mut(key) else {
            return true;
        };
        hold.rels.remove(rel);
        hold.runs = runs_held;
        if hold.rels.is_empty() {
            return true;
        }
        entry.sync_set();
        false
    }

    /// Release every hold of this watcher. Calling it again releases nothing.
    pub(crate) fn leave(&mut self) {
        for (repo_ref, project) in std::mem::take(&mut self.projects) {
            self.pollers.release(&project, &self.key(&repo_ref));
        }
    }
}

impl Drop for PeerWatcher {
    fn drop(&mut self) {
        self.leave();
    }
}

/// Start the poller of the project of `dir`, with `key` its first watcher.
fn start(
    dir: &PeerDir<'_>,
    key: &NudgeKey,
    nudge_tx: &UnboundedSender<(String, String)>,
    daemon_id: Option<&str>,
) -> Polled {
    let set = PeerWatchSet::new(dir.rel, dir.runs);
    // Joined before the task starts: a poll answered before the join would
    // find no watcher, and that ends the poller.
    let nudges = PeerNudges::default();
    nudges.join(key.clone(), nudge_tx.clone());
    let sub = format!("{}-{}", daemon_id.unwrap_or("daemon"), ulid::Ulid::new());
    let repo = PolledRepo {
        repo_ref: dir.repo_ref.to_owned(),
        slug: dir.slug.to_owned(),
    };
    let task = spawn_peer_tree_poller(
        dir.peer.clone(),
        repo,
        sub.clone(),
        set.clone(),
        nudges.clone(),
    );
    Polled {
        poller: PeerTreePoller {
            task,
            set,
            peer: dir.peer.clone(),
            sub,
        },
        nudges,
        holds: BTreeMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    use axum::extract::State;
    use axum::routing::post;
    use axum::Json;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
    use tokio::sync::Semaphore;

    use super::*;

    const REPO_REF: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAA/owner/repo";

    /// What a fake peer counts, and the answers the test lets it give.
    #[derive(Clone, Default)]
    struct Counts {
        polls: Arc<AtomicUsize>,
        in_flight: Arc<AtomicUsize>,
        most_in_flight: Arc<AtomicUsize>,
        closes: Arc<AtomicUsize>,
        /// One permit lets one held poll answer that `docs` changed.
        answers: Arc<Answers>,
    }

    /// The answers the test gives, none to start with.
    struct Answers(Semaphore);

    impl Default for Answers {
        fn default() -> Self {
            Self(Semaphore::new(0))
        }
    }

    impl Counts {
        fn polls(&self) -> usize {
            self.polls.load(Ordering::SeqCst)
        }

        fn most_in_flight(&self) -> usize {
            self.most_in_flight.load(Ordering::SeqCst)
        }

        fn closes(&self) -> usize {
            self.closes.load(Ordering::SeqCst)
        }
    }

    /// A poll the fake peer holds, counted until its handler ends or is dropped.
    struct InFlight(Arc<AtomicUsize>);

    impl Drop for InFlight {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Hold the poll until the test gives an answer.
    async fn poll(State(counts): State<Counts>) -> Json<serde_json::Value> {
        counts.polls.fetch_add(1, Ordering::SeqCst);
        let now = counts.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        counts.most_in_flight.fetch_max(now, Ordering::SeqCst);
        let _held = InFlight(Arc::clone(&counts.in_flight));
        match counts.answers.0.acquire().await {
            Ok(permit) => {
                permit.forget();
                Json(serde_json::json!({ "dirty": [{ "path": "docs" }] }))
            }
            Err(_) => Json(serde_json::json!({ "dirty": [] })),
        }
    }

    async fn close(State(counts): State<Counts>) -> Json<serde_json::Value> {
        counts.closes.fetch_add(1, Ordering::SeqCst);
        Json(serde_json::json!({}))
    }

    /// A fake peer on its own port that holds every tree poll.
    async fn fake_peer() -> (Counts, peer::PeerDescriptor) {
        let counts = Counts::default();
        let app = axum::Router::new()
            .route("/api/peer/tree/poll", post(poll))
            .route("/api/peer/tree/close", post(close))
            .with_state(counts.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind a fake peer");
        let port = listener.local_addr().expect("the fake peer address").port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let descriptor = peer::PeerDescriptor {
            daemon_id: "01ARZ3NDEKTSV4RRFFQ69G5FAA".to_owned(),
            name: "peer".to_owned(),
            avatar: String::new(),
            address: "127.0.0.1".to_owned(),
            port,
            environment: "WSL: Ubuntu".to_owned(),
            os: String::new(),
            token: "peer-token".to_owned(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            nudge: None,
            tunnel: None,
        };
        (counts, descriptor)
    }

    /// The dir `docs` of the peer repo.
    fn docs(peer: &peer::PeerDescriptor) -> PeerDir<'_> {
        PeerDir {
            peer,
            slug: "owner/repo",
            repo_ref: REPO_REF,
            rel: "docs",
            runs: false,
        }
    }

    /// A watcher of `pollers` for one tab, and where its nudges arrive.
    fn tab(pollers: &Arc<PeerPollers>) -> (PeerWatcher, UnboundedReceiver<(String, String)>) {
        let (nudge_tx, nudges) = unbounded_channel();
        (pollers.watcher(nudge_tx, None), nudges)
    }

    /// Whether `holds` becomes true within five seconds.
    async fn becomes(holds: impl Fn() -> bool) -> bool {
        for _ in 0..250 {
            if holds() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    #[tokio::test]
    async fn two_tabs_watching_one_peer_project_make_one_long_poll() {
        let (counts, descriptor) = fake_peer().await;
        let pollers = Arc::new(PeerPollers::default());
        let (mut first, mut first_nudges) = tab(&pollers);
        let (mut second, mut second_nudges) = tab(&pollers);
        first.watch(&docs(&descriptor));
        second.watch(&docs(&descriptor));
        assert!(becomes(|| counts.polls() >= 1).await, "the peer is polled");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(counts.most_in_flight(), 1, "one poll at a time");

        counts.answers.0.add_permits(1);
        for nudges in [&mut first_nudges, &mut second_nudges] {
            let nudge = tokio::time::timeout(Duration::from_secs(5), nudges.recv()).await;
            assert_eq!(nudge, Ok(Some((REPO_REF.to_owned(), "docs".to_owned()))));
        }
        assert_eq!(counts.most_in_flight(), 1, "still one poll at a time");
    }

    #[tokio::test]
    async fn the_shared_peer_poller_stops_after_its_last_watcher() {
        let (counts, descriptor) = fake_peer().await;
        let pollers = Arc::new(PeerPollers::default());
        let (mut first, _first_nudges) = tab(&pollers);
        let (mut second, _second_nudges) = tab(&pollers);
        first.watch(&docs(&descriptor));
        second.watch(&docs(&descriptor));
        assert!(becomes(|| counts.polls() >= 1).await, "the peer is polled");

        first.unwatch(REPO_REF, "docs", false);
        second.unwatch(REPO_REF, "docs", false);
        assert!(
            becomes(|| counts.closes() == 1).await,
            "the peer is told the poll ended"
        );
        let polls = counts.polls();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(counts.polls(), polls, "no poll after the last watcher");
    }

    #[tokio::test]
    async fn the_shared_peer_poller_keeps_polling_for_its_other_watcher() {
        let (counts, descriptor) = fake_peer().await;
        let pollers = Arc::new(PeerPollers::default());
        let (mut first, _first_nudges) = tab(&pollers);
        let (mut second, mut second_nudges) = tab(&pollers);
        first.watch(&docs(&descriptor));
        second.watch(&docs(&descriptor));
        assert!(becomes(|| counts.polls() >= 1).await, "the peer is polled");

        first.unwatch(REPO_REF, "docs", false);
        counts.answers.0.add_permits(1);
        let nudge = tokio::time::timeout(Duration::from_secs(5), second_nudges.recv()).await;
        assert_eq!(nudge, Ok(Some((REPO_REF.to_owned(), "docs".to_owned()))));
        assert_eq!(counts.closes(), 0, "the peer is not told the poll ended");
        second.unwatch(REPO_REF, "docs", false);
    }

    #[tokio::test]
    async fn a_new_watcher_does_not_join_a_poll_task_that_ended() {
        let (counts, descriptor) = fake_peer().await;
        let pollers = Arc::new(PeerPollers::default());
        let (mut first, _first_nudges) = tab(&pollers);
        first.watch(&docs(&descriptor));
        assert!(becomes(|| counts.polls() >= 1).await, "the peer is polled");
        let ended = pollers
            .lock()
            .values()
            .map(|p| p.poller.task.abort_handle())
            .next();
        ended.expect("the project has a poller").abort();
        assert!(
            becomes(|| pollers.lock().values().all(|p| p.poller.task.is_finished())).await,
            "the poll task ends"
        );

        let (mut second, mut second_nudges) = tab(&pollers);
        second.watch(&docs(&descriptor));
        // Two: the peer may still hold the poll of the ended task.
        counts.answers.0.add_permits(2);
        let nudge = tokio::time::timeout(Duration::from_secs(5), second_nudges.recv()).await;
        assert_eq!(nudge, Ok(Some((REPO_REF.to_owned(), "docs".to_owned()))));
        first.leave();
        second.leave();
    }
}
