//! The cloud sends of a main daemon for its peers (ADR-0103 and ADR-0072 D8, amendments
//! 2026-12-14). A main daemon with its own connection claims each peer of its peers folder
//! ([`claim`]); for a peer that gave it the claim and whose vault space is on, it watches the
//! folder of each vault checkout through the shared peer pollers. A nudge, or a read of the
//! vault list, that shows a new hash starts the timer of that vault; when it ends, the main
//! daemon sends the vault under the peer's host and posts the result back to the peer.
//!
//! The first hash seen of a vault is kept, not sent, unless the peer lists a change of it
//! that waits for a send, or no send of it yet. The operator may ask for a send now
//! ([`SendNow`]), with no wait. Each send runs on a task of its own, so a long upload holds up
//! neither the claim rounds nor the other peers; a vault is sent once at a time.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::CloudStorage;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::peer::PeerDescriptor;
use crate::routes::{PeerDir, PeerPollers, PeerWatcher};
use crate::vault::{self, ListedState, VaultList};

mod calls;
mod claim;
mod now;

use calls::{read_list, send_one};
use claim::Claimed;
use now::NowAsk;
pub(crate) use now::SendNow;

/// How often the sender reads again the vault list of each peer whose claim it holds.
pub(crate) const VAULT_LIST_EVERY: Duration = Duration::from_mins(5);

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
    /// Where the sends the operator asks for now arrive.
    pub(crate) now: SendNow,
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

/// A send that ended: the vault, and the hash it sent, or `None` when nothing was sent.
type Done = (VaultKey, Option<String>);

/// The state of a running sender.
struct Sends {
    sender: CloudSender,
    watcher: PeerWatcher,
    due: UnboundedSender<VaultKey>,
    done: UnboundedSender<Done>,
    peers: BTreeMap<String, PeerSends>,
    timers: BTreeMap<VaultKey, JoinHandle<()>>,
    /// The sends that run, by vault.
    sending: BTreeMap<VaultKey, JoinHandle<()>>,
    /// The operators who wait for the end of the send of a vault they asked for now.
    waiters: BTreeMap<VaultKey, Vec<oneshot::Sender<bool>>>,
}

/// Where the nudges of the watched folders, the ended timers and the ended sends arrive.
struct Inbox {
    nudges: UnboundedReceiver<(String, String)>,
    due: UnboundedReceiver<VaultKey>,
    done: UnboundedReceiver<Done>,
    now: UnboundedReceiver<NowAsk>,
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
            Some(key) = inbox.due.recv() => sends.send(key),
            Some((key, hash)) = inbox.done.recv() => sends.sent(key, hash),
            Some(ask) = inbox.now.recv() => sends.now(ask).await,
        }
    }
    sends.stop();
}

impl Sends {
    fn new(sender: CloudSender) -> (Sends, Inbox) {
        let (nudge_tx, nudges) = unbounded_channel();
        let (due, due_rx) = unbounded_channel();
        let (done, done_rx) = unbounded_channel();
        let (now, now_rx) = unbounded_channel();
        sender.now.attach(now);
        let watcher = sender
            .pollers
            .watcher(nudge_tx, Some(sender.daemon_id.clone()));
        let sends = Sends {
            sender,
            watcher,
            due,
            done,
            peers: BTreeMap::new(),
            timers: BTreeMap::new(),
            sending: BTreeMap::new(),
            waiters: BTreeMap::new(),
        };
        (
            sends,
            Inbox {
                nudges,
                due: due_rx,
                done: done_rx,
                now: now_rx,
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
    /// changed, and of each vault whose change waits with no timer or send running. A peer
    /// that does not answer is left as it is until the next read.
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
        self.start_waiting(id, &list);
    }

    /// Start the timer of each vault of `list` whose change waits, with no timer running and no
    /// send.
    fn start_waiting(&mut self, id: &str, list: &VaultList) {
        for key in waiting(id, list) {
            if !self.timers.contains_key(&key) && !self.sending.contains_key(&key) {
                self.start_timer(key);
            }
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

    /// Keep the hash of each vault of `list`; the answer is the vaults whose hash changed, and
    /// the vaults seen for the first time that were never sent.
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
            let never_sent = vault.state == ListedState::None;
            if old.map_or(never_sent, |old| old != vault.hash) {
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

    /// Start the send of the vault `key`, whose timer ended, on a task of its own; its end
    /// arrives as [`Done`]. A vault still sending starts its timer again.
    fn send(&mut self, key: VaultKey) {
        self.timers.remove(&key);
        if self.sending.contains_key(&key) {
            self.start_timer(key);
            return;
        }
        if !self.is_taken(&key.peer) {
            return;
        }
        let Some(peer) = self.peers.get(&key.peer) else {
            return;
        };
        let descriptor = peer.descriptor.clone();
        let (sender, done, sent) = (self.sender.clone(), self.done.clone(), key.clone());
        let task = tokio::spawn(async move {
            let hash = send_one(&sender, &descriptor, &sent).await;
            if done.send((sent, hash)).is_err() {
                tracing::debug!("the cloud sender stopped before a send ended");
            }
        });
        self.sending.insert(key, task);
    }

    /// The send of the vault `key` ended: keep the hash it sent while the claim holds.
    fn sent(&mut self, key: VaultKey, hash: Option<String>) {
        self.sending.remove(&key);
        self.answer_waiters(&key, hash.is_some());
        let Some(hash) = hash else {
            return;
        };
        if !self.is_taken(&key.peer) {
            return;
        }
        if let Some(peer) = self.peers.get_mut(&key.peer) {
            peer.stamps.insert(key, hash);
        }
    }

    fn stop(&mut self) {
        let timers = std::mem::take(&mut self.timers);
        let sending = std::mem::take(&mut self.sending);
        self.waiters.clear();
        for (_, task) in timers.into_iter().chain(sending) {
            task.abort();
        }
        self.watcher.leave();
    }
}

/// The vaults of `list`, of the peer `id`, whose change waits for a send.
fn waiting(id: &str, list: &VaultList) -> Vec<VaultKey> {
    list.vaults
        .iter()
        .filter(|vault| vault.pending_since.is_some())
        .map(|vault| VaultKey {
            peer: id.to_owned(),
            repo: vault.repo.clone(),
            checkout: vault.checkout.clone(),
        })
        .collect()
}

/// The reference the watcher names a repo of the peer `id` by.
fn repo_ref(id: &str, repo: &str) -> String {
    format!("{id}/{repo}")
}

#[cfg(test)]
mod claim_tests;
#[cfg(test)]
mod now_tests;
#[cfg(test)]
mod pending_tests;
#[cfg(test)]
mod send_tests;
#[cfg(test)]
mod tests;
