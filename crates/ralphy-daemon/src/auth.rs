//! The daemon's bind policy and access token (docs/adr/0032 §4): the guardrail
//! that keeps a network `--bind` from ever serving an unauthenticated socket.
//!
//! Two pieces live here:
//! - The **token store**: a mint-once 256-bit access token in the global store
//!   (`<home>/.ralphy/daemon-token`, mode 0600), a SEPARATE file from
//!   `daemon.toml` so its lifecycle survives a re-`daemon setup` (which
//!   overwrites name/avatar via `identity::baptize`).
//! - The **[`AuthPolicy`]**: a loopback bind serves without a token; a
//!   non-loopback bind REQUIRES a bearer and fails closed when none resolves —
//!   the daemon must never begin serving an unauthenticated network listener.
//!
//! Pure sync, path-explicit like `identity`: tests pass a temp path and never
//! mutate the process-global env (the `RALPHY_*_DIR` env-race trap).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::PoisonError;
use std::sync::{Mutex, RwLock};
use std::time::Instant;

use anyhow::Result;
use subtle::ConstantTimeEq;
use tokio::sync::watch;

use crate::{cookie, epoch, totp};

mod boot;
mod host;
mod policy;
mod revoked;
mod session;
mod throttle;
mod token;

pub(crate) use boot::{token_at_boot, LoginKeeper};
pub(crate) use host::host_name;
use host::{allowed_host_set, declared_host_set, host_eq, origin_host};
pub(crate) use host::{normalize_declared, Front};
pub(crate) use policy::set_marker;
pub use policy::{
    compute_policy, has_public_name_in, remote_images_enabled_in, remote_images_path_in,
    require_login_enabled_in, require_login_path_in, require_token_enabled_in,
    require_token_path_in, set_remote_images_in, set_require_login_in, set_require_token_in,
    set_web_content_in, upgrade_with_session, web_content_enabled_in, web_content_path_in,
    AuthPolicy, Credentials, LoginOutcome, Requirements,
};
pub use revoked::{revoked_logins_path_in, RevokedLogins};
pub(crate) use session::OLD_COOKIE_SECS;
pub use session::{LoginAttempt, SessionAuth};
use throttle::LoginThrottle;
pub use token::{
    effective_token_from, ensure_token_at, env_token, generate_token, load_token, load_token_from,
    loopback_token, os_default_store, rotate_token_in, same_dir, save_token_to, store_dir,
    stored_token, token_path, token_path_in, TOKEN_ENV,
};

/// The daemon's live auth state (ADR-0032 amendment §A/§B): a runtime-swappable
/// [`AuthPolicy`] plus the identity needed to recompute it (bind IP, signing
/// token, session epoch). The middleware and the login/security routes hold an
/// `Arc<AuthState>`; a security mutation calls [`AuthState::rebuild`] and the
/// next request sees the new policy — no restart. This is the state §4 captured
/// once at boot, now made mutable behind an `RwLock` (cheap: the policy clones
/// via `Arc`, and the guard is never held across an `.await`).
pub struct AuthState {
    policy: RwLock<AuthPolicy>,
    bind_ip: IpAddr,
    /// The address the listener actually bound, so the middleware can name the
    /// daemon's OWN origin when refusing a cross-site request. The port matters:
    /// another app on a different loopback port is a different origin.
    bound_addr: SocketAddr,
    token: LiveToken,
    epoch: epoch::SessionEpoch,
    /// The anti-replay last-step store path (amendment §D). The real store under
    /// `boot`; a detached temp path for `localhost`/`fixed` so tests never touch
    /// the global store.
    last_step_path: PathBuf,
    /// The revoked-login list, shared with any `Session` policy inside.
    revoked: RevokedLogins,
    /// The file of the list: the real store under `boot`, a detached temp
    /// path for `localhost`/`fixed`, as `last_step_path` is.
    revoked_path: PathBuf,
    /// Held across the read, change and write of a revoke, so two revokes at
    /// once do not lose one.
    revoke_lock: Mutex<()>,
    throttle: Mutex<LoginThrottle>,
    /// Every host spelling that names this daemon: derived from the bind, plus
    /// whatever the operator declared. See [`allowed_host_set`].
    allowed_hosts: Vec<String>,
    /// The operator-declared subset. Kept apart because a declared host may sit
    /// behind a TLS-terminating reverse proxy, so its origin carries a scheme and
    /// port this listener never sees — [`AuthState::same_origin`] relaxes those two
    /// for declared hosts only, never for the derived ones.
    declared_hosts: Vec<String>,
    loosened: Loosened,
    /// Whether the last rebuild found the require-login marker on and no
    /// armed seed: the first half of the setup gate (ADR-0102 D6).
    login_lacks_seed: AtomicBool,
    /// The names this daemon sets, reads and clears its cookies under.
    cookie_names: cookie::CookieNames,
}

/// What this daemon knows about its token beside the policy that asks for it.
#[derive(Default)]
struct LiveToken {
    /// The store whose token this daemon may replace; `None` for a detached state.
    store: Option<PathBuf>,
    /// The signing-key fallback when the on-disk token is absent (e.g. handed via env then
    /// stripped): the token of the start, then the one that replaced it.
    fallback: Mutex<Option<String>>,
    /// The operator gave the token in the environment: Ralphy never replaces it.
    from_env: AtomicBool,
    /// The token that the operator gave in the environment, also when it is not in use.
    given: Mutex<Option<String>>,
    /// Whether the token waits for its replacement (ADR-0109 D6), as of the last rebuild.
    waits: AtomicBool,
    /// Held by a rebuild and by a replacement, so neither puts back a token the other ended.
    changing: Mutex<()>,
    /// The old cookie that still works after a replacement.
    old_cookie: Mutex<Option<session::OldCookie>>,
    /// How many replacements this daemon made; the number of the last one.
    replacements: AtomicU64,
    /// Sent when the token can be another one than before.
    changed: watch::Sender<()>,
}

/// The flags that loosen a content policy, as last read from disk by
/// [`AuthState::rebuild`], so a response picks its policy without a disk read.
/// Independent data: `Relaxed` is enough.
#[derive(Default)]
struct Loosened {
    remote_images: AtomicBool,
    web_content: AtomicBool,
}

/// Prints only the addresses: the policy and the boot token hold secrets.
impl std::fmt::Debug for AuthState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthState")
            .field("bind_ip", &self.bind_ip)
            .field("bound_addr", &self.bound_addr)
            .finish_non_exhaustive()
    }
}

impl AuthState {
    /// The names of this daemon's session and device cookies.
    pub fn cookie_names(&self) -> &cookie::CookieNames {
        &self.cookie_names
    }

    /// The port this daemon's listener actually bound. The peer probe compares a
    /// descriptor's announced port against it to refuse dialling itself
    /// (ADR-0052 §2 — both daemons default to the same port and WSL's relay
    /// publishes the peer's on this side).
    pub fn bound_port(&self) -> u16 {
        self.bound_addr.port()
    }

    /// Whether this request's `Origin` is the daemon's own, i.e. NOT cross-site.
    ///
    /// Loopback is not a trust boundary against the operator's OWN browser: any
    /// web page they visit can address `127.0.0.1`, and a WebSocket handshake is
    /// never CORS-preflighted — RFC 6455 §10.2 puts the origin check on the
    /// server. A browser always supplies `Origin` on scripted WS connections and
    /// on cross-site form POSTs, so a present-and-foreign `Origin` is the signal.
    ///
    /// An ABSENT `Origin` passes: that is a same-origin navigation or a
    /// non-browser client (curl, a machine bearer client), which loopback already
    /// treats as the operator. A browser cannot suppress the header on the paths
    /// that matter, so this is not a browser-reachable hole.
    ///
    /// The accepted set follows the BIND (`allowed_host_set`), not a hardcoded
    /// loopback list: §4 makes a network bind the remote-access path, and pinning
    /// this to loopback refused the operator's own browser over Tailscale.
    pub fn same_origin(&self, origin: Option<&str>) -> bool {
        let Some(origin) = origin else { return true };
        let port = self.bound_addr.port();
        // `null` (sandboxed iframe, `file://` document) has no `://` and matches
        // nothing below — it stays explicitly foreign.
        if self.allowed_hosts.iter().any(|host| {
            origin.eq_ignore_ascii_case(&format!("http://{}:{port}", origin_host(host)))
        }) {
            return true;
        }
        // A DECLARED host is the operator's own front door and may be fronted by a
        // TLS-terminating reverse proxy (`tailscale serve`), which rewrites the
        // scheme to https and drops the port to the scheme default. So declared
        // hosts match on the host alone here, and `own_origin` checks the rest.
        // Derived spellings stay strict above: another app on a different port of
        // the same address is a different origin.
        let Some((scheme, authority)) = origin.split_once("://") else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return false;
        }
        // An origin is scheme + authority only; anything with a path is malformed.
        if authority.is_empty() || authority.contains('/') {
            return false;
        }
        let name = host_name(authority);
        !name.is_empty() && self.declared_hosts.iter().any(|h| host_eq(h, name))
    }

    /// [`Self::same_origin`], and for a declared host also the port and scheme the browser
    /// used: another service on another port of that name is another origin.
    pub(crate) fn own_origin(&self, origin: Option<&str>, front: &Front<'_>) -> bool {
        // Also behind an https front: dev tunnels rewrites `Origin` to this form.
        let derived = |o: &str| {
            let port = self.bound_addr.port();
            let mut own = self.allowed_hosts.iter();
            own.any(|h| o.eq_ignore_ascii_case(&format!("http://{}:{port}", origin_host(h))))
        };
        self.same_origin(origin) && origin.is_none_or(|o| derived(o) || front.serves(o))
    }

    /// Whether this request's `Host` names an address this daemon answers on.
    /// Defence against DNS rebinding: an attacker domain that re-resolves to the
    /// daemon's IP becomes genuinely same-origin, so `Origin` alone would accept
    /// its later requests. A NAME is what rebinding needs, and a name passes only
    /// if the operator declared it. An absent `Host` passes — HTTP/1.1 requires
    /// one, so absence means a non-browser caller (and axum's own test transport
    /// omits it).
    pub fn host_allowed(&self, host: Option<&str>) -> bool {
        let Some(host) = host else { return true };
        let name = host_name(host);
        if name.is_empty() {
            return false;
        }
        // Under a loopback or wildcard bind, any loopback literal is the daemon
        // itself (Linux routes all of 127/8 there). Literals are not rebindable.
        if (self.bind_ip.is_loopback() || self.bind_ip.is_unspecified())
            && name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        {
            return true;
        }
        self.allowed_hosts.iter().any(|h| host_eq(h, name))
    }

    /// The last consumed TOTP step (anti-replay, amendment §D), or `None`.
    pub fn last_step(&self) -> Option<u64> {
        totp::load_last_step_from(&self.last_step_path)
            .ok()
            .flatten()
    }

    /// Record a consumed TOTP step. Best-effort: a failed write only weakens
    /// anti-replay, never blocks a valid login.
    pub fn record_step(&self, step: u64) {
        if let Err(e) = totp::save_last_step_to(step, &self.last_step_path) {
            tracing::warn!(error = %e, "failed to record the TOTP step for anti-replay");
        }
    }

    /// The current policy (cheap clone under a short read lock).
    pub fn policy(&self) -> AuthPolicy {
        self.policy
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The live session epoch (shared with any `Session` policy inside).
    pub fn epoch(&self) -> &epoch::SessionEpoch {
        &self.epoch
    }

    /// Read the revoked-login list from disk into the shared handle. It holds
    /// `revoke_lock` from the read to the swap, so a revoke cannot land
    /// between them and be undone in memory.
    fn reload_revoked(&self) -> Result<()> {
        let _held = self
            .revoke_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entries = revoked::load(&self.revoked_path, crate::routes::now_unix())?;
        self.revoked.replace(entries);
        Ok(())
    }

    /// Whether the operator opted into remote images (the CSP `img-src https:`).
    pub fn remote_images(&self) -> bool {
        self.loosened.remote_images.load(Ordering::Relaxed)
    }

    /// Whether login is required and no seed is armed, as of the last rebuild.
    pub fn login_lacks_seed(&self) -> bool {
        self.login_lacks_seed.load(Ordering::Relaxed)
    }

    /// Whether an HTML file that runs its scripts may load from the web.
    pub fn web_content(&self) -> bool {
        self.loosened.web_content.load(Ordering::Relaxed)
    }

    /// Revoke one login: put `login` on the revoked-login list until no cookie
    /// of it can still be valid, write the list, and refuse that login's
    /// cookies from the next check on. The list is not changed when the write
    /// fails.
    pub fn revoke_login(&self, login: cookie::LoginId, now: u64) -> Result<()> {
        let _held = self
            .revoke_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entries = revoked::load(&self.revoked_path, now)?;
        let cap = now.saturating_add(cookie::REMEMBERED_ABSOLUTE_TTL_SECS);
        let entries = revoked::add(entries, login, cap, now);
        revoked::write(&self.revoked_path, &entries)?;
        self.revoked.replace(entries);
        Ok(())
    }

    /// Whether `login` was revoked.
    pub fn login_revoked(&self, login: &cookie::LoginId) -> bool {
        self.revoked.contains(login)
    }

    /// Invalidate every outstanding session cookie (bump the epoch). Real
    /// server-side logout (amendment §B).
    pub fn invalidate_sessions(&self) -> Result<()> {
        self.epoch.bump().map(|_| ())
    }

    /// Consult the login throttle: `Err(retry_after_secs)` while locked out,
    /// `Ok(())` when a login attempt may proceed (amendment §D).
    pub fn throttle_check(&self) -> std::result::Result<(), u64> {
        self.throttle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .check(Instant::now())
    }

    /// Record a failed login (grows the lockout) or a success (clears it).
    pub fn throttle_record(&self, success: bool) {
        let mut t = self.throttle.lock().unwrap_or_else(PoisonError::into_inner);
        if success {
            t.reset();
        } else {
            t.record_failure(Instant::now());
        }
    }
}

/// Constant-time byte equality: length-checked, then `subtle` compares the
/// whole slice, so the compare time does not vary with how many leading bytes
/// match. Avoids a timing side-channel on the token. The length is not secret.
pub(crate) fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod old_cookie_tests;
