//! What the daemon keeps in memory about its store: the protection level it read at start and
//! the secrets that do not open (ADR-0109 D5, D7). Doctor, the attention list and Settings
//! read this one fact; none of them opens a secret to learn it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use super::error::{Reason, StoreKeyError};
use super::secret::Secret;
use super::{advice, ProtectionLevel};

/// The facts of every store this process has worked on, by store.
pub(crate) static KEPT: LazyLock<Kept> = LazyLock::new(Kept::default);

/// Which part of a store does not open.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Subject {
    StoreKey,
    Secret(Secret),
}

/// One thing that does not open, and why. No byte of a secret is here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Closed {
    subject: Subject,
    /// Whether it does not open because of the store key or the record of the first sealing.
    by_store_key: bool,
    text: String,
    since: String,
}

impl Closed {
    /// The words that tell this failure apart from another: the id of its request.
    pub(crate) fn key(&self) -> String {
        match &self.subject {
            Subject::StoreKey => "store-key".to_owned(),
            Subject::Secret(secret) => {
                let old = if matches!(secret, Secret::OldVaultIdentity { .. }) {
                    ":old"
                } else {
                    ""
                };
                match secret.id() {
                    "" => secret.kind().to_owned(),
                    id => format!("{}:{id}{old}", secret.kind()),
                }
            }
        }
    }

    /// When the failure was first seen (RFC 3339).
    pub(crate) fn since(&self) -> &str {
        &self.since
    }

    /// The secret, the reason and the one action that replaces it (ADR-0109 D5).
    pub(crate) fn text(&self) -> String {
        self.text.clone()
    }
}

#[derive(Default)]
struct Standing {
    level: Option<ProtectionLevel>,
    closed: Vec<Closed>,
}

/// The facts that the daemon keeps, store by store.
#[derive(Default)]
pub(crate) struct Kept {
    stores: Mutex<BTreeMap<PathBuf, Standing>>,
}

impl Kept {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Standing>> {
        self.stores.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_store<T>(&self, store: &Path, change: impl FnOnce(&mut Standing) -> T) -> T {
        change(self.lock().entry(store.to_path_buf()).or_default())
    }

    /// Keeps the level that `store` has, or says that its store key does not open. A failure to
    /// write is not a failure to open: the log has it.
    pub(super) fn level_read(&self, store: &Path, level: &Result<ProtectionLevel, StoreKeyError>) {
        match level {
            Ok(level) => self.with_store(store, |s| {
                s.level = Some(*level);
                s.closed.retain(|c| c.subject != Subject::StoreKey);
            }),
            Err(StoreKeyError::Write(_)) => {}
            Err(e) => self.add(store, Subject::StoreKey, true, advice::of_store_key(e)),
        }
    }

    /// Notes that `secret` of `store` does not open. A second note changes the reason, not the
    /// time.
    pub(super) fn failed(&self, store: &Path, secret: &Secret, reason: &Reason) {
        let subject = Subject::Secret(secret.clone());
        let by_store_key = matches!(reason, Reason::StoreKey(_) | Reason::Record(_));
        let text = match reason {
            Reason::StoreKey(e) => advice::of_store_key(e),
            Reason::Record(e) => advice::of_store_key(&StoreKeyError::Record(e.clone())),
            Reason::OtherStoreKey
            | Reason::NextStoreKey(_)
            | Reason::Damaged
            | Reason::UnknownFormat
            | Reason::Plain
            | Reason::Empty
            | Reason::LeftInSettings(_)
            | Reason::Settings(_)
            | Reason::Read(_)
            | Reason::Write(_) => advice::of_secret(secret, reason),
        };
        self.add(store, subject, by_store_key, text);
    }

    fn add(&self, store: &Path, subject: Subject, by_store_key: bool, text: String) {
        self.with_store(store, |s| {
            match s.closed.iter_mut().find(|c| c.subject == subject) {
                Some(known) => (known.by_store_key, known.text) = (by_store_key, text),
                None => s.closed.push(Closed {
                    subject,
                    by_store_key,
                    text,
                    since: ralphy_time::secs_z(jiff::Timestamp::now()),
                }),
            }
        });
    }

    /// Notes that `secret` of `store` opened, or was written again: it is not closed any more.
    pub(super) fn opened(&self, store: &Path, secret: &Secret) {
        let subject = Subject::Secret(secret.clone());
        self.with_store(store, |s| s.closed.retain(|c| c.subject != subject));
    }

    /// Notes that `ids` are the peers that `store` has: the token of another one is not closed
    /// any more, because the peer is gone.
    pub(crate) fn keep_peers(&self, store: &Path, ids: &[&str]) {
        let is_gone = |c: &Closed| {
            matches!(&c.subject, Subject::Secret(Secret::PeerToken { id })
                if !ids.contains(&id.as_str()))
        };
        self.with_store(store, |s| s.closed.retain(|c| !is_gone(c)));
    }

    /// The level that the daemon read at start; `None` before then, or when the store key does
    /// not open.
    pub(crate) fn level_in(&self, store: &Path) -> Option<ProtectionLevel> {
        self.with_store(store, |s| s.level)
    }

    /// What does not open in `store`, the oldest first. The secrets that wait for the store key
    /// are one entry, the store key: its repair opens them all.
    pub(crate) fn closed_in(&self, store: &Path) -> Vec<Closed> {
        let mut closed = self.with_store(store, |s| s.closed.clone());
        let mut store_key_listed = false;
        closed.retain_mut(|c| {
            if !c.by_store_key {
                return true;
            }
            c.subject = Subject::StoreKey;
            !std::mem::replace(&mut store_key_listed, true)
        });
        closed
    }
}

#[cfg(test)]
mod tests;
