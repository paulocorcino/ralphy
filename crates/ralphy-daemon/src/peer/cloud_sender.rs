//! The cloud sends of a main daemon for its peers (ADR-0103 and ADR-0072 D8, amendments
//! 2026-12-14). A main daemon with its own connection claims each peer of its peers folder
//! ([`claim`]); for a peer that gave it the claim and whose vault space is on, it watches the
//! folder of each vault checkout through the shared peer pollers. A nudge, or a read of the
//! vault list, that shows a new hash starts the timer of that vault; when it ends, the main
//! daemon sends the vault under the peer's host and posts the result back to the peer.
//!
//! The first hash seen of a vault is kept, not sent. One send runs at a time.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::CloudStorage;
use serde::Serialize;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use crate::peer::{self, PeerDescriptor};
use crate::routes::{encode_query_value, PeerDir, PeerPollers, PeerWatcher};
use crate::vault::{self, PeerVault, SendResult, VaultBytes, VaultList};

mod claim;

use claim::Claimed;

/// How often the sender reads again the vault list of each peer whose claim it holds.
pub(crate) const VAULT_LIST_EVERY: Duration = Duration::from_mins(5);

const VAULTS_PATH: &str = "/api/cloud-storage/main/vaults";
const VAULT_PATH: &str = "/api/cloud-storage/main/vault";
const RESULT_PATH: &str = "/api/cloud-storage/main/result";

/// The delays of the sender. A test runs them in milliseconds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    /// How long a vault stays unchanged before it is sent.
    pub(crate) send_delay: Duration,
    pub(crate) list_every: Duration,
    pub(crate) claim_every: Duration,
}

impl Timing {
    /// The delays of a running daemon.
    pub(crate) const DAEMON: Timing = Timing {
        send_delay: vault::SEND_DELAY,
        list_every: VAULT_LIST_EVERY,
        claim_every: claim::EVERY,
    };
}

/// What the sender of a main daemon works with.
#[derive(Clone)]
pub(crate) struct CloudSender {
    pub(crate) storage: Arc<dyn CloudStorage>,
    pub(crate) peers_dir: PathBuf,
    /// This daemon's id, which it claims its peers with.
    pub(crate) daemon_id: String,
    pub(crate) pollers: Arc<PeerPollers>,
    pub(crate) timing: Timing,
}

/// One vault of a peer: the peer, the project and the agent worktree.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct VaultKey {
    peer: String,
    repo: String,
    checkout: Option<String>,
}

/// What the sender keeps of one peer.
struct PeerSends {
    descriptor: PeerDescriptor,
    /// What the last claim of the peer came to.
    claimed: Claimed,
    /// The folders it watches on the peer, as `(repo, rel)`.
    watched: BTreeSet<(String, String)>,
    /// The last hash seen of each vault.
    stamps: BTreeMap<VaultKey, String>,
}

/// The state of a running sender.
struct Sends {
    sender: CloudSender,
    watcher: PeerWatcher,
    due: UnboundedSender<VaultKey>,
    peers: BTreeMap<String, PeerSends>,
    timers: BTreeMap<VaultKey, JoinHandle<()>>,
}

/// Where the nudges of the watched folders and the ended timers arrive.
struct Inbox {
    nudges: UnboundedReceiver<(String, String)>,
    due: UnboundedReceiver<VaultKey>,
}

/// Sends for the peers until the daemon stops. The first claim round runs at once.
pub(crate) async fn run(sender: CloudSender, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let (mut sends, mut inbox) = Sends::new(sender);
    let mut claims = tokio::time::interval(sends.sender.timing.claim_every);
    let mut lists = tokio::time::interval(sends.sender.timing.list_every);
    claims.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    lists.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = claims.tick() => sends.claim_round().await,
            _ = lists.tick() => sends.read_all().await,
            Some((repo_ref, _)) = inbox.nudges.recv() => sends.nudged(&repo_ref).await,
            Some(key) = inbox.due.recv() => sends.send(key).await,
        }
    }
    sends.stop();
}

impl Sends {
    fn new(sender: CloudSender) -> (Sends, Inbox) {
        let (nudge_tx, nudges) = unbounded_channel();
        let (due, due_rx) = unbounded_channel();
        let watcher = sender
            .pollers
            .watcher(nudge_tx, Some(sender.daemon_id.clone()));
        let sends = Sends {
            sender,
            watcher,
            due,
            peers: BTreeMap::new(),
            timers: BTreeMap::new(),
        };
        (
            sends,
            Inbox {
                nudges,
                due: due_rx,
            },
        )
    }

    /// Claim each peer; drop the peers that left the peers folder or refused the claim, and
    /// read the list of a peer that just gave it.
    async fn claim_round(&mut self) {
        let s = &self.sender;
        let claims = claim::claim_round(&s.storage, s.peers_dir.clone(), &s.daemon_id).await;
        let kept: BTreeSet<String> = claims.iter().map(|(d, _)| d.daemon_id.clone()).collect();
        let left: Vec<String> = self
            .peers
            .keys()
            .filter(|id| !kept.contains(*id))
            .cloned()
            .collect();
        for id in left {
            self.forget(&id);
            self.peers.remove(&id);
        }
        for (descriptor, claimed) in claims {
            self.claimed(descriptor, claimed).await;
        }
    }

    async fn claimed(&mut self, descriptor: PeerDescriptor, claimed: Claimed) {
        let id = descriptor.daemon_id.clone();
        let was_taken = self.is_taken(&id);
        let taken = claimed == Claimed::Taken;
        let peer = self.peers.entry(id.clone()).or_insert_with(|| PeerSends {
            descriptor: descriptor.clone(),
            claimed: claimed.clone(),
            watched: BTreeSet::new(),
            stamps: BTreeMap::new(),
        });
        peer.descriptor = descriptor;
        peer.claimed = claimed;
        if !taken {
            self.forget(&id);
        } else if !was_taken {
            self.read(&id).await;
        }
    }

    fn is_taken(&self, id: &str) -> bool {
        self.peers
            .get(id)
            .is_some_and(|peer| peer.claimed == Claimed::Taken)
    }

    /// Read the list of each peer whose claim this daemon holds.
    async fn read_all(&mut self) {
        let taken: Vec<String> = self
            .peers
            .keys()
            .filter(|id| self.is_taken(id))
            .cloned()
            .collect();
        for id in taken {
            self.read(&id).await;
        }
    }

    /// A watched folder of the repo `repo_ref` changed: read its peer's list again.
    async fn nudged(&mut self, repo_ref: &str) {
        if let Some((id, _)) = repo_ref.split_once('/') {
            let id = id.to_owned();
            self.read(&id).await;
        }
    }

    /// Read the vault list of the peer `id`: watch its vault checkouts while its switch is on
    /// and it has no connection of its own, and start the timer of each vault whose hash
    /// changed. A peer that does not answer is left as it is until the next read.
    async fn read(&mut self, id: &str) {
        if !self.is_taken(id) {
            return;
        }
        let Some(peer) = self.peers.get(id) else {
            return;
        };
        let Some(list) = read_list(&peer.descriptor).await else {
            return;
        };
        if !list.vault_space || list.own_connection {
            self.forget(id);
            return;
        }
        self.watch_list(id, &list);
        for key in self.compare(id, &list) {
            self.start_timer(key);
        }
    }

    /// Watch the folder of each vault checkout of `list`, and only those.
    fn watch_list(&mut self, id: &str, list: &VaultList) {
        let Some(peer) = self.peers.get_mut(id) else {
            return;
        };
        let wanted: BTreeSet<(String, String)> = list
            .vaults
            .iter()
            .map(|v| (v.repo.clone(), v.rel.clone()))
            .collect();
        for (repo, rel) in peer.watched.difference(&wanted) {
            self.watcher.unwatch(&repo_ref(id, repo), rel, false);
        }
        for (repo, rel) in wanted.difference(&peer.watched) {
            let repo_ref = repo_ref(id, repo);
            self.watcher.watch(&PeerDir {
                peer: &peer.descriptor,
                slug: repo,
                repo_ref: &repo_ref,
                rel,
                runs: false,
            });
        }
        peer.watched = wanted;
    }

    /// Keep the hash of each vault of `list`; the answer is the vaults whose hash changed.
    fn compare(&mut self, id: &str, list: &VaultList) -> Vec<VaultKey> {
        let Some(peer) = self.peers.get_mut(id) else {
            return Vec::new();
        };
        let mut changed = Vec::new();
        let mut listed = BTreeSet::new();
        for vault in &list.vaults {
            let key = VaultKey {
                peer: id.to_owned(),
                repo: vault.repo.clone(),
                checkout: vault.checkout.clone(),
            };
            let old = peer.stamps.insert(key.clone(), vault.hash.clone());
            if old.is_some_and(|old| old != vault.hash) {
                changed.push(key.clone());
            }
            listed.insert(key);
        }
        peer.stamps.retain(|key, _| listed.contains(key));
        changed
    }

    /// Start the timer of `key` again; when it ends, the vault is due.
    fn start_timer(&mut self, key: VaultKey) {
        if let Some(old) = self.timers.remove(&key) {
            old.abort();
        }
        let (due, delay, sent) = (self.due.clone(), self.sender.timing.send_delay, key.clone());
        let timer = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            if due.send(sent).is_err() {
                tracing::debug!("the cloud sender stopped before a vault was due");
            }
        });
        self.timers.insert(key, timer);
    }

    /// Stop watching the peer `id` and drop its stamps and timers.
    fn forget(&mut self, id: &str) {
        let Some(peer) = self.peers.get_mut(id) else {
            return;
        };
        for (repo, rel) in std::mem::take(&mut peer.watched) {
            self.watcher.unwatch(&repo_ref(id, &repo), &rel, false);
        }
        peer.stamps.clear();
        self.timers.retain(|key, timer| {
            let kept = key.peer != id;
            if !kept {
                timer.abort();
            }
            kept
        });
    }

    /// Send the vault `key`, whose timer ended, and keep the hash it sent.
    async fn send(&mut self, key: VaultKey) {
        self.timers.remove(&key);
        if !self.is_taken(&key.peer) {
            return;
        }
        let Some(peer) = self.peers.get(&key.peer) else {
            return;
        };
        let descriptor = peer.descriptor.clone();
        let Some(hash) = send_one(&self.sender, &descriptor, &key).await else {
            return;
        };
        if let Some(peer) = self.peers.get_mut(&key.peer) {
            peer.stamps.insert(key, hash);
        }
    }

    fn stop(&mut self) {
        for (_, timer) in std::mem::take(&mut self.timers) {
            timer.abort();
        }
        self.watcher.leave();
    }
}

/// The reference the watcher names a repo of the peer `id` by.
fn repo_ref(id: &str, repo: &str) -> String {
    format!("{id}/{repo}")
}

/// The vault list of `peer`, or `None` when it did not give one.
async fn read_list(peer: &PeerDescriptor) -> Option<VaultList> {
    match peer::client::get(peer, VAULTS_PATH).await {
        Ok((200, body)) => match serde_json::from_slice(&body) {
            Ok(list) => Some(list),
            Err(e) => {
                let id = &peer.daemon_id;
                tracing::debug!(daemon_id = %id, error = %e, "a vault list is unreadable");
                None
            }
        },
        Ok((status, _)) => {
            tracing::debug!(daemon_id = %peer.daemon_id, status, "the peer gave no vault list");
            None
        }
        Err(e) => {
            let error = format!("{e:#}");
            tracing::debug!(daemon_id = %peer.daemon_id, %error, "the peer gave no vault list");
            None
        }
    }
}

/// The bytes of the vault `key` of `peer`, asked by the main daemon `main`.
async fn read_bytes(peer: &PeerDescriptor, key: &VaultKey, main: &str) -> Option<VaultBytes> {
    let checkout = key.checkout.as_deref().map_or_else(String::new, |c| {
        format!("&checkout={}", encode_query_value(c))
    });
    let (repo, main) = (encode_query_value(&key.repo), encode_query_value(main));
    let path = format!("{VAULT_PATH}?repo={repo}&main={main}{checkout}");
    match peer::client::get_vault(peer, &path).await {
        Ok((200, body)) => match serde_json::from_slice(&body) {
            Ok(given) => Some(given),
            Err(e) => {
                let id = &peer.daemon_id;
                tracing::debug!(daemon_id = %id, error = %e, "the vault bytes are unreadable");
                None
            }
        },
        Ok((status, _)) => {
            tracing::debug!(daemon_id = %peer.daemon_id, status, "the peer gave no vault bytes");
            None
        }
        Err(e) => {
            let error = format!("{e:#}");
            tracing::debug!(daemon_id = %peer.daemon_id, %error, "the peer gave no vault bytes");
            None
        }
    }
}

/// The body of `POST /api/cloud-storage/main/result`.
#[derive(Serialize)]
struct ResultPost<'a> {
    main: &'a str,
    repo: &'a str,
    checkout: Option<&'a str>,
    #[serde(flatten)]
    result: &'a SendResult,
}

/// Send the vault `key` of `peer` and post the result to the peer. The answer is the hash of
/// the bytes it sent, or `None` when nothing was sent.
async fn send_one(sender: &CloudSender, peer: &PeerDescriptor, key: &VaultKey) -> Option<String> {
    let list = read_list(peer).await?;
    let listed = list
        .vaults
        .into_iter()
        .find(|v| v.repo == key.repo && v.checkout == key.checkout)?;
    let given = read_bytes(peer, key, &sender.daemon_id).await?;
    let (storage, host) = (Arc::clone(&sender.storage), list.host);
    let sent = tokio::task::spawn_blocking(move || {
        let vault = PeerVault {
            host: &host,
            listed: &listed,
        };
        vault::send_for_peer(storage.as_ref(), &vault, &given, jiff::Timestamp::now())
    })
    .await;
    let result = match sent {
        Ok(Ok(result)) => result,
        Ok(Err(not)) => {
            let id = &peer.daemon_id;
            tracing::warn!(daemon_id = %id, ?not, "a peer gave bytes that are not its vault");
            return None;
        }
        Err(e) => {
            tracing::warn!(error = %e, "the cloud send of a peer vault stopped");
            return None;
        }
    };
    post_result(peer, key, &sender.daemon_id, &result).await;
    Some(result.hash)
}

/// Post `result` to `peer`, which records it as a send of its own.
async fn post_result(peer: &PeerDescriptor, key: &VaultKey, main: &str, result: &SendResult) {
    let post = ResultPost {
        main,
        repo: &key.repo,
        checkout: key.checkout.as_deref(),
        result,
    };
    let body = match serde_json::to_value(&post) {
        Ok(body) => body,
        Err(e) => {
            tracing::warn!(error = %e, "the result of a send could not be written");
            return;
        }
    };
    match peer::client::post_json(peer, RESULT_PATH, &body).await {
        Ok((200, _)) => {}
        Ok((status, _)) => {
            tracing::info!(daemon_id = %peer.daemon_id, status, "the peer did not record a send");
        }
        Err(e) => {
            let error = format!("{e:#}");
            tracing::info!(daemon_id = %peer.daemon_id, %error, "the peer did not record a send");
        }
    }
}

#[cfg(test)]
mod claim_tests;
#[cfg(test)]
mod tests;
