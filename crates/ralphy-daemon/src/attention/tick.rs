//! The attention tick (docs/adr/0085 D10, D11): every [`EVERY`] it reads the
//! live run snapshots of each registered repo and the final snapshots in its
//! run folders, works out the attention list,
//! and pushes `attention.dirty` when the list changed. A run is another
//! process that writes only files, so only a read of the files shows its
//! change; a console's agent state also changes by the clock alone (a
//! console goes silent with no event), and the same tick sees that.
//!
//! The tick also looks at the turns the consoles finished, and opens a
//! request for the ones the operator marked ([`done`]), and at the open
//! vaults whose password check is due ([`vault_checks`]).
//!
//! The route reads the runs this tick read last, so the list it serves and
//! the list the push announced are the same list.
//!
//! A daemon that sends Telegram messages also reads each peer's own list on
//! every [`PEER_READ_TICKS`]th tick ([`peer_requests`]), for the peers'
//! console requests and for whether the operator is at a page of the peer.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use tokio::sync::broadcast;

use super::dismissals::Dismissals;
use super::done::{self, DeskFiles, Marks};
use super::finals::Finals;
use super::telegram::Notifier;
use super::{from_peer, list, AttentionRequest, PeerReader, RunSource, RunsRead, VaultCheck};
use crate::peer::join::{read_peer_lists, PeerJoin, PeerList};
use crate::registry;
use crate::routes::{push, Push};
use crate::session::{SessionInfo, SessionManager};

/// How often the tick reads the runs.
pub(crate) const EVERY: Duration = Duration::from_secs(3);

/// The Telegram sender reads the peers' requests on every fifth tick: once
/// every 15 s at [`EVERY`], so each peer gets 4 such requests a minute.
pub(crate) const PEER_READ_TICKS: u32 = 5;

/// The run snapshots of the last tick, shared with the route.
pub(crate) type Runs = Arc<Mutex<RunsRead>>;

/// The dismissals, shared by the tick and the route.
pub(crate) type Dismissed = Arc<Mutex<Dismissals>>;

/// The live and the finished runs of every registered repo, in key order. A
/// repo that is not reachable has none; an unreadable registry is logged and
/// has none. `finals` keeps the final snapshots already read.
fn read_runs(registry_path: &Path, finals: &mut Finals) -> RunsRead {
    let store = match registry::load_from(registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::warn!(error = %e, "the attention tick could not read the repo registry");
            finals.end_pass();
            return RunsRead::default();
        }
    };
    let mut runs = RunsRead::default();
    for (slug, entry) in store.repos.iter().filter(|(_, e)| e.reachable()) {
        let root = Path::new(&entry.path);
        let listing = ralphy_run_snapshot::list_runs(root, ralphy_proc_util::pid_is_alive);
        runs.live
            .extend(listing.live.into_iter().map(|snapshot| RunSource {
                repo: slug.clone(),
                snapshot,
            }));
        runs.finished
            .extend(finals.of_repo(root, slug, &ralphy_run_snapshot::read_final));
    }
    finals.end_pass();
    let store_dir = registry_path.parent().unwrap_or(registry_path);
    runs.vaults = vault_checks(&store, store_dir, jiff::Timestamp::now());
    let problems = crate::vault::send_problems(store_dir, registry_path);
    runs.cloud = super::cloud::located(&roots(&store), problems);
    runs.sealed = crate::sealed::KEPT.closed_in(store_dir);
    runs
}

/// The due password checks of the vaults open in the daemon store `store_dir`, at `now`,
/// each under the registered repo whose folder holds its checkout. A vault of no registered
/// repo is left out: no page can open it.
pub(crate) fn vault_checks(
    store: &registry::RegistryStore,
    store_dir: &Path,
    now: jiff::Timestamp,
) -> Vec<VaultCheck> {
    let due = crate::vault::due_checks(store_dir, now);
    if due.is_empty() {
        return Vec::new();
    }
    let roots = roots(store);
    due.into_iter()
        .filter_map(|check| {
            let (repo, checkout) = place(&roots, &check.checkout)?;
            Some(VaultCheck {
                repo,
                id: check.id,
                checkout,
                since: check.since.to_string(),
            })
        })
        .collect()
}

/// The canonical folder of each registered repo, under its registry key.
pub(super) type Roots = Vec<(String, PathBuf)>;

pub(super) fn roots(store: &registry::RegistryStore) -> Roots {
    let canonical =
        |(slug, entry): (&String, &registry::RepoEntry)| match std::fs::canonicalize(&entry.path) {
            Ok(root) => Some((slug.clone(), root)),
            Err(e) => {
                tracing::debug!(repo = %slug, error = %e, "skipping a repo in the vault check");
                None
            }
        };
    store.repos.iter().filter_map(canonical).collect()
}

/// The registered repo whose folder holds `checkout`, the deepest one, and the checkout
/// relative to its folder: `None` for the repo's own folder.
pub(super) fn place(roots: &Roots, checkout: &Path) -> Option<(String, Option<String>)> {
    let (slug, root) = roots
        .iter()
        .filter(|(_, root)| checkout.starts_with(root))
        .max_by_key(|(_, root)| root.components().count())?;
    let below = checkout.strip_prefix(root).ok()?;
    let checkout =
        (!below.as_os_str().is_empty()).then(|| below.to_string_lossy().replace('\\', "/"));
    Some((slug.clone(), checkout))
}

/// The list of `sessions` now, the runs `runs` and the `dismissed` ids. A
/// poisoned dismissal lock is logged and dismisses nothing.
pub(crate) fn list_with(
    sessions: &SessionManager,
    runs: &RunsRead,
    dismissed: &Dismissed,
) -> Vec<AttentionRequest> {
    list_of(&sessions.list_at(SystemTime::now()), runs, dismissed)
}

/// [`list_with`], for the consoles `consoles` already read.
fn list_of(
    consoles: &[SessionInfo],
    runs: &RunsRead,
    dismissed: &Dismissed,
) -> Vec<AttentionRequest> {
    match dismissed.lock() {
        Ok(dismissed) => list(consoles, runs, &|request| dismissed.hides(request)),
        Err(e) => {
            tracing::warn!(error = %e, "the attention dismissals are poisoned");
            list(consoles, runs, &|_| false)
        }
    }
}

/// What the peers' own lists hold for the Telegram sender.
#[derive(Debug, Default, Clone)]
pub(crate) struct PeerRequests {
    /// The peers' requests, with the peer's daemon id before their `id` and
    /// their `console`: two daemons' `console:1` stay two requests, and the
    /// link names the peer's console. The repo stays the peer's slug, as a
    /// person reads it.
    pub(crate) requests: Vec<AttentionRequest>,
    /// What each peer that answered said of the operator's presence.
    pub(crate) present: Vec<bool>,
    /// The peers that did not answer.
    pub(crate) unanswered: Vec<String>,
    /// The peers whose machine has no bot: this daemon sends their runs.
    pub(crate) bot_less: HashSet<String>,
}

/// The own list of each peer of `peers`, read as the route reads it. An
/// empty peers folder is none: a daemon built with no store.
pub(crate) async fn peer_requests(peers: &PeerJoin) -> PeerRequests {
    if peers.peers_dir().as_os_str().is_empty() {
        return PeerRequests::default();
    }
    let (lists, unanswered) = read_peer_lists(peers).await;
    let mut read = PeerRequests {
        unanswered,
        ..PeerRequests::default()
    };
    for PeerList { daemon_id, list } in lists {
        read.present.push(list.present.unwrap_or(false));
        if list.own_bot == Some(false) {
            read.bot_less.insert(daemon_id.clone());
        }
        read.requests.extend(
            list.requests
                .into_iter()
                .filter_map(|request| from_peer(&daemon_id, request, PeerReader::Person)),
        );
    }
    read
}

/// What the last tick saw: each request's id, detail and repo, the done
/// marks it looked at, and the final snapshots it read.
#[derive(Default)]
pub(crate) struct Seen {
    last: Vec<(String, Option<String>, Option<String>)>,
    marks: Marks,
    finals: Finals,
}

impl Seen {
    /// Whether the ids, details or repos of `requests` differ from the last list
    /// seen, which `requests` then becomes. A request's age is not a change.
    fn changed(&mut self, requests: &[AttentionRequest]) -> bool {
        let next: Vec<_> = requests
            .iter()
            .map(|r| (r.id.clone(), r.detail.clone(), r.repo.clone()))
            .collect();
        let changed = next != self.last;
        self.last = next;
        changed
    }
}

/// One tick: read the runs, open the requests of the finished turns the
/// operator marked, keep both for the route, push `attention.dirty` when
/// the list changed, and send the console requests that wait for an
/// operator who is away ([`Notifier`]).
pub(crate) async fn tick_once(
    files: &DeskFiles,
    sessions: &SessionManager,
    (runs, dismissed): (&Runs, &Dismissed),
    (seen, telegram): (&mut Seen, &mut Notifier),
    pushes: &broadcast::Sender<Push>,
) {
    let path = files.registry.clone();
    let mut finals = std::mem::take(&mut seen.finals);
    let joined = tokio::task::spawn_blocking(move || (read_runs(&path, &mut finals), finals)).await;
    let mut read = match joined {
        Ok((read, finals)) => {
            seen.finals = finals;
            read
        }
        Err(e) => {
            tracing::warn!(error = %e, "the attention tick could not read the runs");
            return;
        }
    };
    let fresh = seen.marks.fresh(&sessions.turn_ends());
    if !fresh.is_empty() {
        done::fire(&mut seen.marks, &fresh, files, pushes).await;
    }
    read.done = seen.marks.open().to_vec();
    read.vault_full = crate::vault::full_vaults();
    let consoles = sessions.list_at(SystemTime::now());
    let requests = list_of(&consoles, &read, dismissed);
    match runs.lock() {
        Ok(mut kept) => *kept = read,
        Err(e) => tracing::warn!(error = %e, "the attention runs are poisoned"),
    }
    if seen.changed(&requests) {
        push(pushes, Push::Attention);
    }
    telegram.tick(&requests).await;
}

/// Tick every `every` ([`EVERY`] in the daemon) until the daemon stops.
pub(crate) async fn run(
    files: DeskFiles,
    sessions: Arc<SessionManager>,
    (runs, dismissed): (Runs, Dismissed),
    (pushes, mut telegram): (broadcast::Sender<Push>, Notifier),
    (mut shutdown, every): (tokio::sync::watch::Receiver<bool>, Duration),
) {
    let mut seen = Seen::default();
    let mut every = tokio::time::interval(every);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = every.tick() => {
                tick_once(
                    &files,
                    &sessions,
                    (&runs, &dismissed),
                    (&mut seen, &mut telegram),
                    &pushes,
                )
                .await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ralphy_run_snapshot::{AgentBlock, RunSnapshot};

    fn snapshot(detail: &str) -> RunSnapshot {
        let mut snap = RunSnapshot {
            runid: "01TICK".to_owned(),
            pid: std::process::id(),
            exec_agent: "claude".to_owned(),
            ..RunSnapshot::default()
        };
        snap.phase.state = "executing".to_owned();
        snap.phase.agent = Some(AgentBlock {
            state: "waiting".to_owned(),
            since: "2026-10-28T11:00:00-03:00".to_owned(),
            detail: Some(detail.to_owned()),
        });
        snap
    }

    /// The files the tick reads: the registry, and a desk that is not there.
    fn files_of(dir: &tempfile::TempDir, registry_path: &Path) -> DeskFiles {
        DeskFiles {
            desk: dir.path().join("desk.toml"),
            registry: registry_path.to_path_buf(),
        }
    }

    /// A sender with no config: it sends nothing.
    fn no_telegram() -> Notifier {
        Notifier::new(
            PathBuf::default(),
            (
                crate::presence_board::Shared::default(),
                crate::telegram_state::SharedClaim::default(),
            ),
            Arc::new(PeerJoin::new(PathBuf::default())),
            None,
        )
    }

    /// Whether the tick sent one push, and only one.
    fn pushed(rx: &mut broadcast::Receiver<Push>) -> bool {
        match rx.try_recv() {
            Ok(p) => {
                assert_eq!(p, Push::Attention);
                assert!(rx.try_recv().is_err(), "one push per tick");
                true
            }
            Err(_) => false,
        }
    }

    #[tokio::test]
    async fn attention_push_fires_only_on_a_change() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).expect("create the repo dir");
        let registry_path = dir.path().join("repos.toml");
        let mut reg = registry::RegistryStore::default();
        reg.upsert("owner/tick", &repo.to_string_lossy());
        registry::save_to(&reg, &registry_path).expect("save the registry");
        let files = files_of(&dir, &registry_path);
        let sessions = SessionManager::new();
        let runs = Runs::default();
        let dismissed = Dismissed::default();
        let mut seen = Seen::default();
        let mut telegram = no_telegram();
        let (tx, mut rx) = broadcast::channel(8);
        macro_rules! tick {
            () => {
                tick_once(
                    &files,
                    &sessions,
                    (&runs, &dismissed),
                    (&mut seen, &mut telegram),
                    &tx,
                )
            };
        }

        tick!().await;
        assert!(!pushed(&mut rx), "an empty list at the start is no change");

        ralphy_run_snapshot::write_atomic(&repo, &snapshot("permission: Bash")).expect("write");
        tick!().await;
        assert!(pushed(&mut rx), "a run that waits is a change");
        tick!().await;
        assert!(!pushed(&mut rx), "the same list is no change");

        ralphy_run_snapshot::write_atomic(&repo, &snapshot("question: Which?")).expect("write");
        tick!().await;
        assert!(pushed(&mut rx), "a new detail is a change");

        std::fs::remove_file(ralphy_run_snapshot::snapshot_path(&repo, "01TICK"))
            .expect("remove the snapshot");
        tick!().await;
        assert!(pushed(&mut rx), "a run that left is a change");
        tick!().await;
        assert!(!pushed(&mut rx), "the same empty list is no change");
    }

    #[tokio::test]
    async fn a_removed_run_folder_ends_the_request() {
        a_removed_folder_ends_its_request_after(1).await;
    }

    #[tokio::test]
    async fn a_removed_folder_with_a_held_final_ends_its_request() {
        a_removed_folder_ends_its_request_after(3).await;
    }

    /// Tick `ticks` times with a final in the folder, remove the folder, tick.
    async fn a_removed_folder_ends_its_request_after(ticks: usize) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let repo = dir.path().join("repo");
        let run_dir = repo.join(".ralphy").join("runs").join("20261028-100000");
        std::fs::create_dir_all(&run_dir).expect("create the run folder");
        let registry_path = dir.path().join("repos.toml");
        let mut reg = registry::RegistryStore::default();
        reg.upsert("owner/tick", &repo.to_string_lossy());
        registry::save_to(&reg, &registry_path).expect("save the registry");
        let mut done = snapshot("unused");
        done.phase.agent = None;
        done.issues = vec![ralphy_run_snapshot::IssueBlock {
            number: 71,
            status: "blocked".to_owned(),
            ..ralphy_run_snapshot::IssueBlock::default()
        }];
        std::fs::write(
            ralphy_run_snapshot::final_snapshot_path(&run_dir),
            serde_json::to_vec(&done).expect("a snapshot serializes"),
        )
        .expect("write the final snapshot");
        let files = files_of(&dir, &registry_path);
        let sessions = SessionManager::new();
        let runs = Runs::default();
        let dismissed = Dismissed::default();
        let mut seen = Seen::default();
        let mut telegram = no_telegram();
        let (tx, mut rx) = broadcast::channel(8);
        let ids = |runs: &Runs| -> Vec<String> {
            let read = runs.lock().expect("the runs lock").clone();
            list_with(&sessions, &read, &dismissed)
                .into_iter()
                .map(|r| r.id)
                .collect()
        };

        for _ in 0..ticks {
            tick_once(
                &files,
                &sessions,
                (&runs, &dismissed),
                (&mut seen, &mut telegram),
                &tx,
            )
            .await;
        }
        assert!(pushed(&mut rx), "a finished run's request is a change");
        assert_eq!(ids(&runs), ["issue:20261028-100000:71"]);

        std::fs::remove_dir_all(&run_dir).expect("remove the run folder");
        tick_once(
            &files,
            &sessions,
            (&runs, &dismissed),
            (&mut seen, &mut telegram),
            &tx,
        )
        .await;
        assert!(pushed(&mut rx), "a request that ended is a change");
        assert_eq!(ids(&runs), Vec::<String>::new());
    }
}
