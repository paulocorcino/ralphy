//! The record of a replacement of the peer key, as it is on disk (ADR-0110 D6).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::super::generation::{self, Generation};
use super::super::{
    current_public_line, exists, key_body, key_path_in, owner_only, public_line, read_header,
    sealed, KeyLock,
};
use super::HostsLeft;
use crate::peer::{read_store, PeerDescriptor, PeerReject};
use crate::sealed::StoreLock;

const RECORD_FILE: &str = "peer-key-replacement.json";
const RECORD_VERSION: u32 = 1;

/// How old the last sign-in with the new key can be on a host that does not answer when
/// the new key is put in use. Somebody can have changed the keys file there since then.
const PROOF_HOLDS: Duration = Duration::from_hours(7 * 24);

/// The replacement that runs in a store. It has no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replacement {
    version: u32,
    /// The generation that takes the place of the key in use.
    new: String,
    /// Each host whose old line Ralphy still has to remove, by its daemon id.
    pub hosts: BTreeMap<String, HostLines>,
    pub old_bodies: Vec<OldBody>,
}

/// The lines of the peer key in the keys file of one host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostLines {
    pub name: String,
    /// When a sign-in with the new key last worked, in seconds since 1970; `None` when the
    /// host refused this key after that.
    pub proven: Option<u64>,
    pub old_line_removed: bool,
    /// When a run last tried this host, in seconds since 1970.
    #[serde(default)]
    pub tried: u64,
    /// A write of the keys file failed there, and no run found the file whole since then.
    pub damaged: Option<DamagedKeys>,
}

/// A keys file that a failed write can have damaged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamagedKeys {
    /// The file on the host that has the whole text.
    pub copy: String,
    /// The SHA-256 of each whole text, in hex: the one before the write, and the one of
    /// `copy`.
    pub whole: [String; 2],
}

impl HostLines {
    /// The lines of `host`, which can still have an old one.
    pub fn of(host: &PeerDescriptor, new_key_works: bool) -> HostLines {
        HostLines {
            name: host.name.clone(),
            proven: new_key_works.then(now),
            old_line_removed: false,
            tried: 0,
            damaged: None,
        }
    }

    /// Whether the old key can go, as far as this host is known.
    fn has_the_new_line(&self) -> bool {
        let age = self.proven.and_then(|at| now().checked_sub(at));
        age.is_some_and(|age| age <= PROOF_HOLDS.as_secs())
    }

    /// Whether the next step of the replacement needs this host: the new line until the
    /// new key is in use, then the end of the old one.
    fn wait(&self, new_key_in_use: bool) -> bool {
        if new_key_in_use {
            !self.old_line_removed
        } else {
            !self.has_the_new_line()
        }
    }
}

/// The public body of an old key, and the forgotten hosts that can still hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldBody {
    pub body: String,
    pub hosts: Vec<ForgottenHost>,
}

impl OldBody {
    pub fn public_line(&self) -> String {
        public_line(&self.body)
    }
}

/// A host that this computer no longer knows. A name can be used again by another
/// host, so the daemon id says which one it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgottenHost {
    pub id: String,
    pub name: String,
}

/// The hosts of the peer store.
pub(super) struct Known {
    hosts: Vec<PeerDescriptor>,
    /// Each file that does not read. It can be a host that uses the peer key.
    unread: Vec<String>,
}

impl Known {
    pub(super) fn read(store: &Path) -> Known {
        let (mut hosts, rejected) = read_store(&store.join("peers"));
        let mut unread = Vec::new();
        for reject in rejected {
            match reject {
                PeerReject::ClosedToken { host, .. } => hosts.push(*host),
                PeerReject::Malformed { file, .. }
                | PeerReject::IncompatibleVersion { file, .. }
                | PeerReject::DuplicateIdentity { file, .. }
                | PeerReject::Unreadable { path: file, .. } => unread.push(file),
            }
        }
        hosts.retain(|host| host.tunnel.is_some());
        Known { hosts, unread }
    }

    fn with_the_peer_key(&self) -> impl Iterator<Item = &PeerDescriptor> {
        self.hosts.iter().filter(|host| uses_peer_key(host))
    }
}

pub(super) fn uses_peer_key(host: &PeerDescriptor) -> bool {
    host.tunnel.as_ref().is_some_and(|t| t.uses_peer_key)
}

impl Replacement {
    /// The replacement that runs in `store`; `None` only when there is no record.
    pub fn read(store: &Path) -> Result<Option<Replacement>> {
        generation::read_naming(
            &record_path(store),
            RECORD_VERSION,
            |record: &Replacement| (record.version, &record.new),
        )
    }

    /// Whether the pointer names the new key: every host has its line.
    pub fn new_key_in_use(&self, store: &Path) -> Result<bool> {
        Ok(generation::current(store)?.as_ref() == Some(&self.generation()))
    }

    /// Whether a run has work on `host`: it waits for the new line, or it still has
    /// an old one.
    pub(crate) fn waits_for(&self, store: &Path, host: &PeerDescriptor) -> Result<bool> {
        let in_use = self.new_key_in_use(store)?;
        Ok(match self.hosts.get(&host.daemon_id) {
            Some(lines) => lines.wait(in_use),
            // No run has seen it yet.
            None => !in_use && uses_peer_key(host),
        })
    }

    /// Whether the host `id` can hold an old line, as far as the record knows.
    pub fn knows(&self, id: &str) -> bool {
        self.hosts.contains_key(id) || self.forgotten().any(|host| host.id == id)
    }

    /// Each forgotten host that can still hold an old line.
    pub fn forgotten(&self) -> impl Iterator<Item = &ForgottenHost> {
        self.old_bodies.iter().flat_map(|old| &old.hosts)
    }

    /// Whether each host that uses the peer key accepts the new one. It fails when a
    /// descriptor does not read, because that host can be one that does not.
    pub(super) fn every_host_has_the_new_line(&self, known: &Known) -> Result<bool> {
        let ready = known.with_the_peer_key().all(|host| {
            let lines = self.hosts.get(&host.daemon_id);
            lines.is_some_and(HostLines::has_the_new_line)
        });
        if ready && !known.unread.is_empty() {
            bail!(
                "the SSH key in use stays, because Ralphy cannot read {}: that host can still \
                 need this key",
                known.unread.join(", ")
            );
        }
        Ok(ready)
    }

    /// The hosts that the record still names, after [`Replacement::follow`].
    pub(super) fn left(&self, store: &Path, known: &Known) -> Result<HostsLeft> {
        let in_use = self.new_key_in_use(store)?;
        let mut waiting = Vec::new();
        let mut damaged = Vec::new();
        for host in &known.hosts {
            let name = host.name.clone();
            match self.hosts.get(&host.daemon_id) {
                Some(HostLines {
                    damaged: Some(keys),
                    ..
                }) => damaged.push((name, keys.copy.clone())),
                Some(lines) if lines.wait(in_use) => waiting.push(name),
                Some(_) | None => {}
            }
        }
        let forgotten: BTreeMap<_, _> = self.forgotten().map(|h| (&h.id, &h.name)).collect();
        Ok(HostsLeft {
            waiting,
            damaged,
            forgotten: forgotten.into_values().cloned().collect(),
            unread: known.unread.clone(),
        })
    }

    pub(super) fn set_lines(&mut self, id: &str, lines: Option<HostLines>) {
        self.drop_forgotten(id);
        match lines {
            Some(lines) => self.hosts.insert(id.to_owned(), lines),
            None => self.hosts.remove(id),
        };
    }

    pub(super) fn generation(&self) -> Generation {
        Generation::named(&self.new)
    }

    /// Brings the record up to the hosts that `store` knows, and to the key in use.
    pub(super) fn follow(&mut self, store: &Path, known: &Known) -> Result<()> {
        let in_use = self.new_key_in_use(store)?;
        if !in_use {
            self.add_the_key_in_use(store)?;
        }
        for host in &known.hosts {
            let was_forgotten = self.drop_forgotten(&host.daemon_id);
            let waits = !in_use && uses_peer_key(host);
            if waits || was_forgotten {
                let lines = HostLines::of(host, in_use);
                self.hosts.entry(host.daemon_id.clone()).or_insert(lines);
            }
        }
        // A file that does not read can be the descriptor of any of them.
        if known.unread.is_empty() {
            let is_known = |id: &String| known.hosts.iter().any(|host| host.daemon_id == *id);
            let gone: Vec<String> = self
                .hosts
                .keys()
                .filter(|id| !is_known(id))
                .cloned()
                .collect();
            for id in gone {
                self.forget(&id);
            }
        }
        Ok(())
    }

    /// The key in use changes when it was lost and a host was added again.
    pub(super) fn add_the_key_in_use(&mut self, store: &Path) -> Result<()> {
        let line = current_public_line(store)?;
        if let Some(body) = line.as_deref().and_then(key_body) {
            if self.old_bodies.iter().all(|old| old.body != body) {
                self.old_bodies.push(OldBody {
                    body: body.to_owned(),
                    hosts: Vec::new(),
                });
            }
        }
        Ok(())
    }

    /// Takes the host `id` out of the wait. Its id and name go to the old bodies
    /// when it can still hold them.
    pub(super) fn forget(&mut self, id: &str) {
        let Some(lines) = self
            .hosts
            .remove(id)
            .filter(|lines| !lines.old_line_removed)
        else {
            return;
        };
        self.drop_forgotten(id);
        for old in &mut self.old_bodies {
            old.hosts.push(ForgottenHost {
                id: id.to_owned(),
                name: lines.name.clone(),
            });
        }
    }

    /// Whether `id` was a forgotten host.
    pub(super) fn drop_forgotten(&mut self, id: &str) -> bool {
        let before = self.forgotten().count();
        for old in &mut self.old_bodies {
            old.hosts.retain(|host| host.id != id);
        }
        self.forgotten().count() != before
    }

    /// Whether no host can hold an old line, and no old key file is left.
    fn is_done(&self, store: &Path) -> Result<bool> {
        Ok(self.new_key_in_use(store)?
            && self.hosts.values().all(|lines| lines.old_line_removed)
            && self.forgotten().next().is_none()
            && self.old_file(store)?.is_none())
    }

    /// The key file with no generation, when it is of an old key of this record.
    fn old_file(&self, store: &Path) -> Result<Option<PathBuf>> {
        let path = key_path_in(store);
        if !exists(&path)? {
            return Ok(None);
        }
        let is_ours = read_header(&sealed::read_plain(&path)?).is_ok_and(|header| {
            let same = |old: &OldBody| old.body == header.public_body;
            self.old_bodies.iter().any(same)
        });
        Ok(is_ours.then_some(path))
    }

    /// Writes the record, or deletes it when nothing is left to do.
    pub(in crate::peer::key) fn save(&self, lock: &KeyLock<'_>) -> Result<()> {
        let path = record_path(lock.store());
        if self.is_done(lock.store())? {
            return generation::remove_file(&path);
        }
        let text = serde_json::to_vec_pretty(self)
            .context("writing the record of the replacement of the peer key")?;
        owner_only::write_owner_only(&path, &text)
    }

    /// Deletes each file of an old key. The new key is in use.
    pub(super) fn delete_old_keys(&self, lock: &KeyLock<'_>) -> Vec<anyhow::Error> {
        let mut failed = match StoreLock::take(lock.store()) {
            Ok(store_lock) => lock.sweep(&store_lock),
            Err(e) => vec![anyhow::Error::msg(e)],
        };
        failed.extend(self.delete_old_file(lock.store()).err());
        failed
    }

    fn delete_old_file(&self, store: &Path) -> Result<()> {
        let Some(path) = self.old_file(store)? else {
            return Ok(());
        };
        generation::remove_file(&generation::public_path(&path))?;
        generation::remove_file(&path)
    }
}

impl KeyLock<'_> {
    /// The replacement that runs, or a new one of the key in use. `None` when the
    /// store has no peer key. No file of the new key is made here.
    pub(in crate::peer::key) fn replacement(&self) -> Result<Option<Replacement>> {
        if let Some(record) = Replacement::read(self.store())? {
            return Ok(Some(record));
        }
        if current_public_line(self.store())?.is_none() {
            return Ok(None);
        }
        Ok(Some(Replacement {
            version: RECORD_VERSION,
            new: Generation::random()?.id().to_owned(),
            hosts: BTreeMap::new(),
            old_bodies: Vec::new(),
        }))
    }
}

/// In seconds since 1970.
pub(super) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

pub(super) fn record_path(store: &Path) -> PathBuf {
    generation::folder(store).join(RECORD_FILE)
}
