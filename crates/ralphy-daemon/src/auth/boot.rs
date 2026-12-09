//! The constructors of [`AuthState`] and the rebuild of its policy from the store.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::PoisonError;
use std::sync::{Arc, Mutex, RwLock};

use anyhow::Result;

use super::{
    allowed_host_set, declared_host_set, load_token_from, policy, remote_images_enabled_in,
    require_login_enabled_in, require_token_enabled_in, revoked_logins_path_in, store_dir,
    token_path_in, web_content_enabled_in, AuthPolicy, AuthState, Credentials, LoginThrottle,
    Loosened, Requirements, RevokedLogins,
};
use crate::cookie::CookieNames;
use crate::{epoch, password, totp};

/// The bound address the credential-free constructors report. Tests build a
/// router without a listener, so there is no real address to name; the default
/// port keeps [`AuthState::same_origin`] honest for anything that does send an
/// `Origin`.
fn default_bound_addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], crate::DEFAULT_PORT))
}

impl AuthState {
    /// Boot the auth state for a bind (the composition-root path). Reads the
    /// on-disk seed/password/require-login flag and computes the initial policy;
    /// fails closed exactly where `for_bind` does. The cookie names carry
    /// `daemon_id`, the id of the daemon's identity.
    pub fn boot(
        bound_addr: SocketAddr,
        token: Option<String>,
        epoch: epoch::SessionEpoch,
        declared_hosts: &[String],
        daemon_id: Option<&str>,
    ) -> Result<Arc<AuthState>> {
        let dir = store_dir()?;
        let state = AuthState {
            policy: RwLock::new(AuthPolicy::Localhost),
            bind_ip: bound_addr.ip(),
            bound_addr,
            boot_token: token,
            epoch,
            last_step_path: totp::last_step_path_in(&dir),
            revoked: RevokedLogins::default(),
            revoked_path: revoked_logins_path_in(&dir),
            revoke_lock: Mutex::new(()),
            throttle: Mutex::new(LoginThrottle::new()),
            allowed_hosts: allowed_host_set(bound_addr.ip(), declared_hosts),
            declared_hosts: declared_host_set(declared_hosts),
            loosened: Loosened::default(),
            cookie_names: CookieNames::for_daemon(daemon_id),
        };
        state.rebuild()?;
        Ok(Arc::new(state))
    }

    /// A localhost auth state for tests and callers that want the frictionless
    /// default (no token, no gate). Never fails.
    pub fn localhost() -> Arc<AuthState> {
        let bind_ip = IpAddr::from([127, 0, 0, 1]);
        Arc::new(AuthState {
            policy: RwLock::new(AuthPolicy::Localhost),
            bind_ip,
            bound_addr: default_bound_addr(),
            boot_token: None,
            epoch: epoch::SessionEpoch::in_memory_detached(),
            last_step_path: detached_last_step_path(),
            revoked: RevokedLogins::default(),
            revoked_path: detached_revoked_path(),
            revoke_lock: Mutex::new(()),
            throttle: Mutex::new(LoginThrottle::new()),
            allowed_hosts: allowed_host_set(bind_ip, &[]),
            declared_hosts: Vec::new(),
            loosened: Loosened::default(),
            cookie_names: CookieNames::for_daemon(None),
        })
    }

    /// Wrap a fixed, pre-built policy (tests that drive a specific `Session`/
    /// `Bearer` policy through the router). Rebuild is a no-op relative to the
    /// given policy — it is not recomputed from disk.
    /// A `Session` policy keeps its own revoked-login list: a revoke on this
    /// state changes that list.
    pub fn fixed(policy: AuthPolicy, epoch: epoch::SessionEpoch) -> Arc<AuthState> {
        AuthState::fixed_for_daemon(policy, epoch, None)
    }

    /// [`fixed`](Self::fixed) for the daemon `daemon_id`: the cookie names
    /// carry it.
    pub fn fixed_for_daemon(
        policy: AuthPolicy,
        epoch: epoch::SessionEpoch,
        daemon_id: Option<&str>,
    ) -> Arc<AuthState> {
        let bind_ip = IpAddr::from([127, 0, 0, 1]);
        let revoked = match &policy {
            AuthPolicy::Session(s) => s.revoked.clone(),
            AuthPolicy::Localhost | AuthPolicy::Bearer(_) => RevokedLogins::default(),
        };
        Arc::new(AuthState {
            policy: RwLock::new(policy),
            bind_ip,
            bound_addr: default_bound_addr(),
            boot_token: None,
            epoch,
            last_step_path: detached_last_step_path(),
            revoked,
            revoked_path: detached_revoked_path(),
            revoke_lock: Mutex::new(()),
            throttle: Mutex::new(LoginThrottle::new()),
            allowed_hosts: allowed_host_set(bind_ip, &[]),
            declared_hosts: Vec::new(),
            loosened: Loosened::default(),
            cookie_names: CookieNames::for_daemon(daemon_id),
        })
    }

    /// Recompute the policy from disk (seed, password, require-login flag, token)
    /// and swap it in, and re-read the remote-images flag and the revoked-login
    /// list. Called after any security mutation so the gate takes effect
    /// immediately. The signing key is the on-disk token if present (so a
    /// re-mint wins), else the boot token.
    pub fn rebuild(&self) -> Result<()> {
        let dir = store_dir()?;
        let token = load_token_from(&token_path_in(&dir))?.or_else(|| self.boot_token.clone());
        let seed = totp::load_seed_from(&totp::seed_path_in(&dir))?;
        let pw = password::load_from(&password::password_path_in(&dir))?;
        let require_login = require_login_enabled_in(&dir);
        self.reload_revoked()?;
        let next = policy::compute_policy_with(
            self.bind_ip,
            Credentials {
                token,
                totp: seed,
                password: pw,
            },
            Requirements {
                login: require_login,
                token: require_token_enabled_in(&dir)?,
            },
            policy::Shared {
                epoch: self.epoch.clone(),
                revoked: self.revoked.clone(),
            },
        )?;
        *self.policy.write().unwrap_or_else(PoisonError::into_inner) = next;
        let Loosened {
            remote_images,
            web_content,
        } = &self.loosened;
        remote_images.store(remote_images_enabled_in(&dir), Ordering::Relaxed);
        web_content.store(web_content_enabled_in(&dir), Ordering::Relaxed);
        Ok(())
    }
}

/// A unique throwaway path for a detached auth state's anti-replay store, so
/// tests and the frictionless `Localhost`/`fixed` states never write the real
/// global store (mirrors [`epoch::SessionEpoch::in_memory_detached`]).
pub(super) fn detached_last_step_path() -> PathBuf {
    detached_store_file("ralphy-laststep", "daemon-totp-laststep")
}

/// A unique throwaway path for a detached auth state's revoked-login list.
pub(super) fn detached_revoked_path() -> PathBuf {
    detached_store_file("ralphy-revoked", "daemon-revoked-logins")
}

/// `file` in a new directory `<prefix>-<ulid>` of the temp dir.
fn detached_store_file(prefix: &str, file: &str) -> PathBuf {
    // In its own directory: a write makes the parent owner-only, and on Linux
    // the shared temp dir belongs to root, so a chmod there fails and the file
    // is never written.
    std::env::temp_dir()
        .join(format!("{prefix}-{}", ulid::Ulid::new()))
        .join(file)
}
