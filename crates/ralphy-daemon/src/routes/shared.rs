//! The values every route area shares.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{AgentLocator, PeerPollers, PeerRepoCache, Push, ScanInputs, UsageFlight};
use crate::StorePaths;
use crate::{audit, auth, fleet, identity, peer, rekey, session, watch};

/// The values the route areas share, built once per router. Each area's
/// `<area>_routes` function borrows it and clones what its routes capture.
pub(crate) struct RouterShared {
    /// The daemon identity as it stands now: a reader reads it when it answers.
    pub(crate) identity: identity::LiveIdentity,
    /// This daemon's id as text: what a dispatched child inherits as
    /// `RALPHY_DAEMON_ID` (#168), what `/api/usage` serves, and what a probe
    /// compares against to refuse dialling itself.
    pub(crate) daemon_id: Option<String>,
    /// This daemon's environment label, resolved once: the handshake serves it
    /// so a peer's diagnosis can name WHICH machine answered.
    pub(crate) environment: String,
    /// The port this daemon bound, so a peer probe can refuse to dial itself.
    pub(crate) bound_port: u16,
    pub(crate) registry_path: PathBuf,
    pub(crate) peers_dir: PathBuf,
    /// The peer reads of every route and of the attention tick, shared.
    pub(crate) peer_join: Arc<peer::join::PeerJoin>,
    pub(crate) desk_path: PathBuf,
    pub(crate) usage_dir: PathBuf,
    pub(crate) stores: StorePaths,
    /// Where `/api/release` reads what the watch cached.
    pub(crate) release_store: Option<PathBuf>,
    pub(crate) start: Instant,
    pub(crate) shutdown: tokio::sync::watch::Receiver<bool>,
    pub(crate) auth: Arc<auth::AuthState>,
    pub(crate) roster_locator: AgentLocator,
    pub(crate) sessions: Arc<session::SessionManager>,
    pub(crate) watchers: Arc<watch::WatcherManager>,
    /// One peer tree poller per peer project, shared by every tree connection.
    pub(crate) peer_pollers: Arc<PeerPollers>,
    pub(crate) peer_watch_subs: Arc<fleet::watchsub::WatchSubs>,
    pub(crate) peer_repo_cache: PeerRepoCache,
    pub(crate) heal_memo: rekey::HealMemo,
    pub(crate) run_exits: tokio::sync::broadcast::Sender<String>,
    pub(crate) pushes: tokio::sync::broadcast::Sender<Push>,
    pub(crate) audit: Arc<audit::Audit>,
    /// Whether the operator is at one of this daemon's pages: `/ws` writes
    /// it, the attention tick reads it (ADR-0085 D14).
    pub(crate) presence: crate::presence_board::Shared,
    /// The claim of a main daemon on this one: `POST /api/telegram/main`
    /// writes it, `GET /api/telegram` and the attention tick read it
    /// (ADR-0085 D14).
    pub(crate) telegram_claim: crate::telegram_state::SharedClaim,
    /// The cloud claim of a main daemon on this one: `POST
    /// /api/cloud-storage/main` takes it, and only its holder gets the vault
    /// bytes and posts a result.
    pub(crate) cloud_claim: crate::main_claim::SharedClaim,
    /// Gives each page socket the hold the stop of `serve` waits for.
    pub(crate) page_sockets: crate::mux::Sockets,
    /// How often the attention tick reads the runs.
    pub(crate) attention_every: Duration,
    pub(crate) neighbors: Arc<crate::neighbors::NeighborSearch>,
    /// The runs the attention tick read last.
    pub(crate) runs: crate::attention::tick::Runs,
    /// The quota readings of this daemon's agents (ADR-0098 D4).
    pub(crate) quota: Arc<crate::quota::QuotaState>,
    /// The usage scans in flight, shared by `/api/usage`, `/api/spend` and the peer form.
    pub(crate) usage_scan: Arc<UsageFlight>,
    /// The transcript parses the usage scans keep between requests.
    pub(crate) usage_memo: Arc<std::sync::Mutex<ralphy_usage_scan::FileMemo>>,
    /// The git facts of each repo, read once for `/api/repos` and `/api/fleet`.
    pub(crate) repo_facts: Arc<crate::repo_facts::RepoFactsFlight>,
    /// The storage provider of the vault copies; `None` when none is set.
    pub(crate) cloud_storage: Option<Arc<dyn ralphy_cloud_storage::CloudStorage>>,
    /// Where a vault modal asks the sender for peers for a send now.
    pub(crate) cloud_now: peer::cloud_sender::SendNow,
    /// The updates of hosts that this daemon does.
    pub(crate) host_updates: Arc<crate::update_job::UpdateJobs>,
    /// The CPU and memory of this machine, read every 5 s for the daemon's life.
    pub(crate) machine: Arc<crate::machine::Machine>,
    /// The container engines of this machine, read only when asked.
    pub(crate) containers: Arc<crate::containers::Containers>,
}

impl RouterShared {
    pub(crate) fn scan_inputs(&self) -> ScanInputs {
        ScanInputs {
            usage_dir: self.usage_dir.clone(),
            stores: self.stores.clone(),
            registry_path: self.registry_path.clone(),
            memo: Arc::clone(&self.usage_memo),
        }
    }
}
