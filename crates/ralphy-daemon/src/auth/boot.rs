//! The constructors of [`AuthState`] and the rebuild of its policy from the store.

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use anyhow::Result;

use super::session::{OldCookie, OLD_COOKIE_SECS};
use super::{
    allowed_host_set, declared_host_set, effective_token_from, ensure_token_at, load_token_from,
    policy, remote_images_enabled_in, require_login_enabled_in, require_token_enabled_in,
    revoked_logins_path_in, store_dir, token_path_in, web_content_enabled_in, AuthPolicy,
    AuthState, Credentials, LiveToken, LoginThrottle, Loosened, Requirements, RevokedLogins,
    SessionAuth,
};
use crate::cookie::{CookieNames, LoginId};
use crate::sealed::{self, SealedError};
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
    /// fails closed exactly where `for_bind` does. While the login secrets wait for Windows, the
    /// policy is [`AuthPolicy::Closed`]. The cookie names carry `daemon_id`, the id of the
    /// daemon's identity.
    pub fn boot(
        bound_addr: SocketAddr,
        token: Option<String>,
        epoch: epoch::SessionEpoch,
        declared_hosts: &[String],
        daemon_id: Option<&str>,
    ) -> Result<Arc<AuthState>> {
        let named = (declared_hosts, daemon_id);
        AuthState::boot_in(&store_dir()?, bound_addr, token, epoch, named)
    }

    /// [`boot`](Self::boot) on the store `dir`.
    pub(crate) fn boot_in(
        dir: &Path,
        bound_addr: SocketAddr,
        token: Option<String>,
        epoch: epoch::SessionEpoch,
        (declared_hosts, daemon_id): (&[String], Option<&str>),
    ) -> Result<Arc<AuthState>> {
        let state = AuthState {
            policy: RwLock::new(AuthPolicy::Localhost),
            bind_ip: bound_addr.ip(),
            bound_addr,
            token: LiveToken {
                store: Some(dir.to_path_buf()),
                fallback: Mutex::new(token),
                ..LiveToken::default()
            },
            epoch,
            last_step_path: totp::last_step_path_in(dir),
            revoked: RevokedLogins::default(),
            revoked_path: revoked_logins_path_in(dir),
            revoke_lock: Mutex::new(()),
            throttle: Mutex::new(LoginThrottle::new()),
            allowed_hosts: allowed_host_set(bound_addr.ip(), declared_hosts),
            declared_hosts: declared_host_set(declared_hosts),
            loosened: Loosened::default(),
            login_lacks_seed: AtomicBool::new(false),
            cookie_names: CookieNames::for_daemon(daemon_id),
        };
        if let Err(e) = state.rebuild_in(dir) {
            if !e.is::<WaitsForWindows>() {
                return Err(e);
            }
            tracing::warn!(error = %e, "nobody can sign in until the login secrets open");
            *state.policy.write().unwrap_or_else(PoisonError::into_inner) = AuthPolicy::Closed;
        }
        Ok(Arc::new(state))
    }

    /// A localhost auth state for tests and callers that want the frictionless
    /// default (no token, no gate). Never fails.
    pub fn localhost() -> Arc<AuthState> {
        AuthState::fixed(
            AuthPolicy::Localhost,
            epoch::SessionEpoch::in_memory_detached(),
        )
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
            AuthPolicy::Localhost | AuthPolicy::Bearer(_) | AuthPolicy::Closed => {
                RevokedLogins::default()
            }
        };
        Arc::new(AuthState {
            policy: RwLock::new(policy),
            bind_ip,
            bound_addr: default_bound_addr(),
            token: LiveToken::default(),
            epoch,
            last_step_path: detached_last_step_path(),
            revoked,
            revoked_path: detached_revoked_path(),
            revoke_lock: Mutex::new(()),
            throttle: Mutex::new(LoginThrottle::new()),
            allowed_hosts: allowed_host_set(bind_ip, &[]),
            declared_hosts: Vec::new(),
            loosened: Loosened::default(),
            login_lacks_seed: AtomicBool::new(false),
            cookie_names: CookieNames::for_daemon(daemon_id),
        })
    }

    /// Recompute the policy from disk (seed, password, require-login flag, token)
    /// and swap it in, and re-read the remote-images flag and the revoked-login
    /// list. Called after any security mutation so the gate takes effect
    /// immediately. The signing key is the on-disk token if present (so a
    /// re-mint wins), else the boot token. The live policy stays when a secret
    /// it needs does not open, or when the login is on and its seed is gone.
    pub fn rebuild(&self) -> Result<()> {
        self.rebuild_in(&store_dir()?)
    }

    /// [`rebuild`](Self::rebuild) from the store `dir`.
    pub(crate) fn rebuild_in(&self, dir: &Path) -> Result<()> {
        let _changing = self.changing_token();
        let require = requirements_in(dir)?;
        let credentials = self.credentials_in(dir, require)?;
        let lacks_seed = require.login && credentials.totp.is_none();
        if lacks_seed && crate::setup::read_state(dir)?.is_done() {
            anyhow::bail!(
                "this daemon requires a login, but it has no authenticator — \
                 run `ralphy daemon setup` to add one"
            );
        }
        self.reload_revoked()?;
        let next = policy::compute_policy_with(self.bind_ip, credentials, require, self.shared())?;
        self.put_policy(next, lacks_seed);
        let Loosened {
            remote_images,
            web_content,
        } = &self.loosened;
        remote_images.store(remote_images_enabled_in(dir), Ordering::Relaxed);
        web_content.store(web_content_enabled_in(dir), Ordering::Relaxed);
        self.look_at_the_given_token();
        let waits = self.may_replace_token() && token_waits_in(dir);
        self.token.waits.store(waits, Ordering::Relaxed);
        self.token.changed.send_replace(());
        Ok(())
    }

    /// Whether no browser can open this daemon after the authenticator app of the store `dir` is
    /// removed. A store that does not read counts as yes: the page then warns.
    pub(crate) fn app_removal_locks_out(&self, dir: &Path) -> bool {
        self.policy_without_app(dir).map_or_else(
            |e| {
                let error = format!("{e:#}");
                tracing::warn!(
                    error,
                    "the policy without the authenticator app is not known"
                );
                true
            },
            |policy| !policy.admits_a_browser(),
        )
    }

    /// The policy of the store `dir` with no seed. The removal turns the required login off too.
    fn policy_without_app(&self, dir: &Path) -> Result<AuthPolicy> {
        let require = Requirements {
            login: false,
            ..requirements_in(dir)?
        };
        let credentials = Credentials {
            totp: None,
            ..self.credentials_in(dir, require)?
        };
        policy::compute_policy_with(self.bind_ip, credentials, require, self.shared())
    }

    fn shared(&self) -> policy::Shared {
        policy::Shared {
            epoch: self.epoch.clone(),
            revoked: self.revoked.clone(),
        }
    }

    /// Puts `next` in use. A policy with no seed is open behind the setup gate only, so the gate
    /// closes before the policy is there: this also runs while requests are served.
    fn put_policy(&self, next: AuthPolicy, lacks_seed: bool) {
        if lacks_seed {
            self.login_lacks_seed.store(true, Ordering::SeqCst);
        }
        *self.policy.write().unwrap_or_else(PoisonError::into_inner) = next;
        self.login_lacks_seed.store(lacks_seed, Ordering::SeqCst);
    }

    /// The credentials of the store `dir`. A login that is on needs the token as its
    /// signing key, and a network bind does not start without one, so a token that does not
    /// exist is minted here.
    fn credentials_in(&self, dir: &Path, require: Requirements) -> Result<Credentials> {
        let needed = needs_login_secrets(self.bind_ip, require);
        let token_path = token_path_in(dir);
        let mut token =
            login_secret(needed, load_token_from(&token_path))?.or_else(|| self.fallback_token());
        let totp = login_secret(needed, totp::load_seed_from(&totp::seed_path_in(dir)))?;
        let password = password::load_from(&password::password_path_in(dir));
        let password = login_secret(needed, password)?;
        if require.login && token.is_none() {
            let minted = ensure_token_at(&token_path).map(|(token, _)| Some(token));
            token = login_secret(needed, minted)?;
        }
        Ok(Credentials {
            token,
            totp,
            password,
        })
    }

    fn changing_token(&self) -> MutexGuard<'_, ()> {
        self.token
            .changing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn fallback_token(&self) -> Option<String> {
        self.token
            .fallback
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn may_replace_token(&self) -> bool {
        self.token.store.is_some() && !self.token.from_env.load(Ordering::Relaxed)
    }

    /// Tell which token the operator gave in the environment, if any. A token in use that the
    /// operator gave is never replaced. One that the policy does not use, because the store has
    /// another, is not in use, and the token of the store is Ralphy's own.
    pub(crate) fn set_token_from_env(&self, given: Option<&str>) {
        let mut kept = self
            .token
            .given
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *kept = given.map(str::to_owned);
        drop(kept);
        self.look_at_the_given_token();
        if self.token.from_env.load(Ordering::Relaxed) {
            self.token.waits.store(false, Ordering::Relaxed);
        }
    }

    /// Whether the token in use is the one that the operator gave: another one can be in use
    /// after the token of the store opens.
    fn look_at_the_given_token(&self) {
        let given = self
            .token
            .given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let from_env = given.is_some_and(|given| self.token_now() == Some(given));
        self.token.from_env.store(from_env, Ordering::Relaxed);
    }

    /// Whether the token waits for its replacement (ADR-0109 D6).
    pub(crate) fn token_waits(&self) -> bool {
        self.token.waits.load(Ordering::Relaxed)
    }

    /// The right to replace the token, once every other change of it has ended; `None` when it
    /// does not wait any more. After a turn, also one that failed, the token waits for the next
    /// rebuild.
    pub(crate) fn token_turn(&self) -> Option<TokenTurn<'_>> {
        let changing = self.changing_token();
        let store = self.token.store.as_deref()?;
        if !self.token_waits() {
            return None;
        }
        let turn = TokenTurn {
            state: self,
            store,
            session: self.session()?,
            _changing: changing,
        };
        // Another process can have replaced the token on disk, and a token that is not on disk
        // is not one of Ralphy.
        turn.token_is_on_disk().then_some(turn)
    }

    /// The token that a client of this daemon sends now: the one the policy asks for, or the
    /// one of the store when it asks for none.
    pub(crate) fn token_now(&self) -> Option<String> {
        let store = match self.policy() {
            AuthPolicy::Bearer(token) => return Some(token),
            AuthPolicy::Session(session) => return Some(session.token.clone()),
            AuthPolicy::Localhost | AuthPolicy::Closed => self.token.store.as_deref(),
        };
        let on_disk = store.map_or(Ok(None), |dir| load_token_from(&token_path_in(dir)));
        on_disk
            .unwrap_or_else(|e| {
                tracing::warn!(error = format!("{e:#}"), "the daemon token does not open");
                None
            })
            .or_else(|| self.fallback_token())
    }

    /// A receiver that wakes each time the token can be another one.
    pub(crate) fn token_changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.token.changed.subscribe()
    }
}

/// The right to replace the token, held by one caller at a time.
pub(crate) struct TokenTurn<'a> {
    state: &'a AuthState,
    store: &'a Path,
    session: Arc<SessionAuth>,
    _changing: MutexGuard<'a, ()>,
}

impl TokenTurn<'_> {
    pub(crate) fn store(&self) -> &Path {
        self.store
    }

    fn token_is_on_disk(&self) -> bool {
        match load_token_from(&token_path_in(self.store)) {
            Ok(on_disk) => on_disk.as_ref() == Some(&self.session.token),
            Err(e) => {
                let error = format!("{e:#}");
                tracing::warn!(error, "the daemon token is not replaced: it does not open");
                false
            }
        }
    }

    /// Ask for `token` from now on. The session epoch stays, so an open socket stays open. The
    /// old cookie of the login `by` works for [`OLD_COOKIE_SECS`] more. Returns the number of
    /// this replacement, for [`AuthState::forget_old_cookie`].
    pub(crate) fn put_in_use(&self, token: String, by: LoginId, now: u64) -> u64 {
        let live = &self.state.token;
        let number = live.replacements.fetch_add(1, Ordering::Relaxed) + 1;
        let old = OldCookie {
            token: self.session.token.clone(),
            login: by,
            until: now + OLD_COOKIE_SECS,
            number,
        };
        // Before the policy: a request that reads the new policy finds the old cookie.
        *live
            .old_cookie
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(old);
        *live.fallback.lock().unwrap_or_else(PoisonError::into_inner) = Some(token.clone());
        let next = AuthPolicy::Session(Arc::new(self.session.with_token(token)));
        *self
            .state
            .policy
            .write()
            .unwrap_or_else(PoisonError::into_inner) = next;
        live.changed.send_replace(());
        number
    }
}

impl Drop for TokenTurn<'_> {
    fn drop(&mut self) {
        self.state.token.waits.store(false, Ordering::Relaxed);
    }
}

/// Whether the token of the store `dir` waits for its replacement. A record that does not read
/// starts no replacement.
fn token_waits_in(dir: &Path) -> bool {
    sealed::token_waits(dir).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "the record of the first sealing does not read");
        false
    })
}

/// The token a daemon on `bind_ip` starts with: [`effective_token_from`], where a token that
/// does not open stops the start only when the policy needs it. One that waits for Windows is
/// absent here, and [`AuthState::boot`] then lets nobody in.
pub(crate) fn token_at_boot(bind_ip: IpAddr, env_token: Option<String>) -> Result<Option<String>> {
    let store = store_dir()?;
    let needed = needs_login_secrets(bind_ip, requirements_in(&store)?);
    absent_while_it_waits(login_secret(needed, effective_token_from(env_token)))
}

fn absent_while_it_waits(token: Result<Option<String>>) -> Result<Option<String>> {
    match token {
        Err(e) if e.is::<WaitsForWindows>() => Ok(None),
        read => read,
    }
}

/// Whether the daemon of `store` asks for the access token on 127.0.0.1.
pub(super) fn loopback_asks_for_the_token(store: &Path) -> Result<bool> {
    let bind_ip = crate::listen::recorded_bind(store)?;
    Ok(needs_login_secrets(bind_ip, requirements_in(store)?))
}

fn requirements_in(dir: &Path) -> Result<Requirements> {
    Ok(Requirements {
        login: require_login_enabled_in(dir),
        token: require_token_enabled_in(dir)?,
    })
}

/// Whether the policy is computed from the login secrets: on a network bind, or when a flag
/// asks for a login or for the token. A loopback bind with no flag is open without them.
fn needs_login_secrets(bind_ip: IpAddr, require: Requirements) -> bool {
    !bind_ip.is_loopback() || require.login || require.token
}

/// A login secret as the store gave it. One that does not open is an error when the policy
/// needs it: read as absent, it would open the login. The error says what the operator does
/// (ADR-0109 D5). In any other case the failure is logged.
fn login_secret<T>(needed: bool, read: Result<Option<T>>) -> Result<Option<T>> {
    match read {
        Err(e) if !needed => {
            tracing::warn!(error = format!("{e:#}"), "a login secret does not open");
            Ok(None)
        }
        read => read.map_err(with_action),
    }
}

/// A login secret that can open later with no repair; the text says why it does not open now.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct WaitsForWindows(String);

fn with_action(error: anyhow::Error) -> anyhow::Error {
    match error.downcast_ref::<SealedError>() {
        Some(closed) if closed.waits_for_windows() => {
            anyhow::Error::new(WaitsForWindows(closed.advice()))
        }
        Some(closed) => anyhow::Error::msg(closed.advice()),
        None => error,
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

#[cfg(test)]
mod tests;
