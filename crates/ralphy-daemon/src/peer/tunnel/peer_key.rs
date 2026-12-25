//! The peer key as the tunnels use it (ADR-0110 D4): open in memory from the
//! start of the daemon, with the askpass socket that gives its passphrase to
//! each `ssh`. A reconnect does not need the store.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};

use super::TunnelSpec;
use crate::peer::askpass::{answer_for, KeyRefused, Listener, Registry, Rule};
use crate::peer::key::{current_key, current_key_path, PeerKey};

/// How long after its start an `ssh` can ask: it covers the connection and the
/// key exchange.
const ASK_WITHIN: Duration = Duration::from_secs(60);

/// The key and the socket. Nothing on the reactor takes its lock, which is held
/// while the store opens.
#[derive(Default)]
pub(super) struct KeyInUse {
    registry: Arc<Registry>,
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    key: Option<PeerKey>,
    listener: Option<Listener>,
}

/// How one `ssh` signs in: the spec with the key file it uses, its extra
/// environment, and the nonce that environment names.
pub(super) struct SignIn {
    pub(super) spec: TunnelSpec,
    pub(super) env: Vec<(String, String)>,
    pub(super) ticket: Option<Ticket>,
}

/// The nonce of one `ssh`, forgotten when it is dropped.
pub(super) struct Ticket {
    registry: Arc<Registry>,
    nonce: String,
    key: PathBuf,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.registry.forget(&self.nonce);
    }
}

impl Ticket {
    /// Why the `ssh` of this ticket, whose last line was `said`, did not sign in
    /// with a key that its host accepts.
    pub(super) fn key_refused(&self, said: Option<&str>) -> Option<KeyRefused> {
        KeyRefused::find(&self.key, &self.registry.asked(&self.nonce), said?)
    }
}

impl KeyInUse {
    /// Open the peer key of `store`, when it has one, and start the socket.
    pub(super) fn open(&self, store: &Path) -> Result<()> {
        if current_key_path(store)?.is_some() {
            let mut kept = self.lock();
            kept.key(store)?;
            kept.listener(&self.registry)?;
        }
        Ok(())
    }

    /// The sign-in of the next `ssh` that runs `spec`.
    pub(super) fn sign_in(&self, spec: &TunnelSpec) -> Result<SignIn> {
        let mut spec = spec.clone();
        if !spec.uses_peer_key {
            return Ok(SignIn {
                spec,
                env: Vec::new(),
                ticket: None,
            });
        }
        let mut kept = self.lock();
        let key = kept.key(&crate::auth::store_dir()?)?;
        let rule = Rule::peer_key(&key.path);
        let nonce = self.registry.register(answer_for(&key), rule, ASK_WITHIN);
        let ticket = Ticket {
            registry: Arc::clone(&self.registry),
            nonce,
            key: key.path,
        };
        let env = kept.listener(&self.registry)?.environment(&ticket.nonce);
        spec.identity_file = Some(ticket.key.display().to_string());
        Ok(SignIn {
            spec,
            env,
            ticket: Some(ticket),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Kept {
    /// The key in memory, unless the pointer of `store` names another one that
    /// opens: `ralphy host add` can make a new key while the daemon runs.
    fn key(&mut self, store: &Path) -> Result<PeerKey> {
        let kept = self.key.clone();
        if let Some(key) = &kept {
            let named = current_key_path(store).ok().flatten();
            if named.is_none_or(|path| path == key.path) {
                return Ok(key.clone());
            }
        }
        let opened = current_key(store).and_then(|key| {
            key.context("this computer has no SSH key of Ralphy: add the host again")
        });
        match (opened, kept) {
            (Ok(key), _) => {
                self.key = Some(key.clone());
                Ok(key)
            }
            (Err(e), Some(key)) => {
                tracing::warn!(
                    error = %format!("{e:#}"),
                    "the new peer key does not open, so the tunnels keep the one before it"
                );
                Ok(key)
            }
            (Err(e), None) => Err(e),
        }
    }

    fn listener(&mut self, registry: &Arc<Registry>) -> Result<&Listener> {
        let listener = match self.listener.take() {
            Some(listener) => listener,
            None => Listener::start(Arc::clone(registry))?,
        };
        Ok(self.listener.insert(listener))
    }
}
