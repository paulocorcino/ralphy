//! The relay grants a daemon keeps for the checkouts of its peers (ADR-0092 D10a). The key
//! store keeps them owner-only, so they last across a restart; the browser never sees them.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result};

use super::keystore::KeyStore;
use crate::sealed::{self, Secret};

/// Held across each read and write of the kept grants, so two changes do not lose one.
static WRITING: Mutex<()> = Mutex::new(());

/// The checkout of a peer that a kept grant is for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct PeerCheckout {
    /// The `daemon_id` of the peer.
    pub(crate) peer: String,
    /// The repo, as the peer names it.
    pub(crate) slug: String,
    /// The agent worktree, or "" for the primary checkout.
    pub(crate) checkout: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct KeptGrant {
    at: PeerCheckout,
    token: String,
}

/// The grants a daemon keeps, one for each checkout of a peer, in its key store.
pub(crate) struct Kept {
    path: PathBuf,
}

impl Kept {
    /// The grants kept in the daemon store `store_dir`.
    pub(crate) fn in_store(store_dir: &Path) -> Kept {
        Kept {
            path: KeyStore::in_store(store_dir).peer_grants_path(),
        }
    }

    /// Keeps `token` for `at`, in place of the grant it had.
    pub(crate) fn keep(&self, at: PeerCheckout, token: String) -> Result<()> {
        self.change(|kept| {
            kept.retain(|k| k.at != at);
            kept.push(KeptGrant { at, token });
        })
    }

    /// The grant kept for `at`.
    pub(crate) fn token(&self, at: &PeerCheckout) -> Result<Option<String>> {
        let kept = self.read()?;
        Ok(kept.into_iter().find(|k| k.at == *at).map(|k| k.token))
    }

    /// Lets go of the grant kept for `at`: the peer no longer holds it.
    pub(crate) fn forget(&self, at: &PeerCheckout) -> Result<()> {
        self.change(|kept| kept.retain(|k| k.at != *at))
    }

    /// Lets go of the grants of every peer not in `peers`: the operator removed it.
    pub(crate) fn forget_other_peers(&self, peers: &[&str]) -> Result<()> {
        let gone = |k: &KeptGrant| !peers.contains(&k.at.peer.as_str());
        if !self.read()?.iter().any(gone) {
            return Ok(());
        }
        self.change(|kept| kept.retain(|k| !gone(k)))
    }

    fn change(&self, edit: impl FnOnce(&mut Vec<KeptGrant>)) -> Result<()> {
        let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut kept = self.read()?;
        edit(&mut kept);
        let json = serde_json::to_vec(&kept).context("serializing the kept relay grants")?;
        let json = zeroize::Zeroizing::new(json);
        sealed::seal_owner_only_at(&self.path, &Secret::PeerGrants, &json)?;
        Ok(())
    }

    fn read(&self) -> Result<Vec<KeptGrant>> {
        let parse = |text: &str| serde_json::from_str(text).ok();
        let kept = sealed::open_text(&self.path, &Secret::PeerGrants, parse)?;
        Ok(kept.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests;
