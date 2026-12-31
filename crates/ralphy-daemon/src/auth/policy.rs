//! The [`AuthPolicy`] (docs/adr/0032 §4 and amendment §A): what a request
//! must carry for the daemon's bind, and how the policy is computed and
//! upgraded from the store.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};

use super::{ct_eq, RevokedLogins, SessionAuth};
use crate::{cookie, epoch, password, totp};

/// The outcome of a [`SessionAuth::login_checked`] attempt.
pub enum LoginOutcome {
    /// Credentials verified: send `cookie` (with the `Max-Age` of `kind`) and
    /// persist `step` as the new last consumed TOTP step. `login` is the ID
    /// minted for this login, which the cookie carries.
    Ok {
        cookie: String,
        kind: cookie::SessionKind,
        step: u64,
        login: cookie::LoginId,
    },
    /// The code/password did not verify.
    BadCredential,
    /// The code verified but its step was already consumed — a replay.
    Replayed,
}

/// How a request is authorized for the daemon's bind. A loopback bind trusts the
/// local user (no token); a bearer-only network bind requires the exact token; a
/// [`Session`](AuthPolicy::Session) bind additionally accepts a browser session
/// cookie (people) while the bearer still authorizes machines.
#[derive(Clone)]
pub enum AuthPolicy {
    /// Loopback bind: every request is authorized without a token.
    Localhost,
    /// Network bind: only a request carrying `Authorization: Bearer <token>`
    /// with this exact token is authorized.
    Bearer(String),
    /// Hardened network bind: a machine `Bearer <token>` OR a valid browser
    /// session cookie authorizes. The middleware also drives the login flow
    /// (ADR-0032 §4). Additive so the `Localhost`/`Bearer` call sites stay
    /// untouched.
    Session(Arc<SessionAuth>),
    /// The policy needs a login secret that does not open yet: no request is authorized, by
    /// any credential and from any address (ADR-0109, amendment of 2026-12-31).
    Closed,
}

impl AuthPolicy {
    /// Choose the policy for a bind IP. Loopback → [`AuthPolicy::Localhost`].
    /// Otherwise a non-empty `token` → [`AuthPolicy::Bearer`]; a missing/empty
    /// token FAILS CLOSED with an error naming `ralphy daemon setup` — the daemon
    /// must never begin serving an unauthenticated network socket.
    pub fn for_bind(ip: IpAddr, token: Option<String>) -> Result<AuthPolicy> {
        if ip.is_loopback() {
            return Ok(AuthPolicy::Localhost);
        }
        match token.filter(|t| !t.is_empty()) {
            Some(token) => Ok(AuthPolicy::Bearer(token)),
            None => anyhow::bail!(
                "a non-localhost bind ({ip}) requires an access token, but none is set — \
                 run `ralphy daemon setup` to mint one, or bind 127.0.0.1"
            ),
        }
    }

    /// The wire name of this policy, as reported on `GET /api/session` so the
    /// UI can render honest, bind-specific auth affordances.
    pub fn name(&self) -> &'static str {
        match self {
            AuthPolicy::Localhost => "localhost",
            AuthPolicy::Bearer(_) => "bearer",
            AuthPolicy::Session(_) => "session",
            AuthPolicy::Closed => "closed",
        }
    }

    /// Whether a browser has a way in: no login, or a login page. A browser cannot send the
    /// token that a bearer policy asks for.
    pub(crate) fn admits_a_browser(&self) -> bool {
        match self {
            AuthPolicy::Localhost | AuthPolicy::Session(_) => true,
            AuthPolicy::Bearer(_) | AuthPolicy::Closed => false,
        }
    }

    /// Whether the `Authorization` header authorizes this request. Localhost
    /// always passes; Bearer requires `Bearer <token>` matching the exact token
    /// via a constant-time compare (no timing side-channel on the secret).
    pub fn authorizes(&self, header: Option<&str>) -> bool {
        match self {
            AuthPolicy::Localhost => true,
            AuthPolicy::Bearer(expected) => bearer_matches(header, expected),
            // The machine path under a Session policy: a `Bearer <token>` header
            // still authorizes non-browser clients unchanged (the cookie path is
            // handled by the middleware, which owns `now`).
            AuthPolicy::Session(s) => bearer_matches(header, &s.token),
            AuthPolicy::Closed => false,
        }
    }
}

pub(super) fn bearer_matches(header: Option<&str>, expected: &str) -> bool {
    match header.and_then(|h| h.strip_prefix("Bearer ")) {
        Some(got) => ct_eq(got.as_bytes(), expected.as_bytes()),
        None => false,
    }
}

/// Upgrade a resolved bind policy to a browser-session policy when a TOTP seed is
/// enrolled (issue #179). Maps `Bearer(token)` + `Some(seed)` →
/// `Session(SessionAuth{token, seed, password})`; leaves `Localhost`, and a
/// `Bearer` with no seed, unchanged — honoring the opt-in posture (a network
/// bind with no seed stays bearer-only). `token` is the effective access token
/// captured BEFORE it is stripped from the env; it becomes the cookie signing
/// key.
pub fn upgrade_with_session(
    policy: AuthPolicy,
    token: Option<String>,
    totp: Option<totp::Seed>,
    password: Option<password::Hash>,
    epoch: epoch::SessionEpoch,
) -> AuthPolicy {
    upgrade_with(policy, token, totp, password, Shared::with_epoch(epoch))
}

/// What a `Session` policy shares with the auth state that built it: the
/// session epoch and the revoked-login list.
pub(super) struct Shared {
    pub(super) epoch: epoch::SessionEpoch,
    pub(super) revoked: RevokedLogins,
}

impl Shared {
    /// `epoch`, with a new empty revoked-login list.
    fn with_epoch(epoch: epoch::SessionEpoch) -> Shared {
        Shared {
            epoch,
            revoked: RevokedLogins::default(),
        }
    }
}

/// [`upgrade_with_session`], with what the session shares.
fn upgrade_with(
    policy: AuthPolicy,
    token: Option<String>,
    totp: Option<totp::Seed>,
    password: Option<password::Hash>,
    shared: Shared,
) -> AuthPolicy {
    match (policy, token, totp) {
        (AuthPolicy::Bearer(_), Some(key), Some(seed)) => {
            AuthPolicy::Session(Arc::new(SessionAuth {
                token: key,
                totp: seed,
                password,
                epoch: shared.epoch,
                revoked: shared.revoked,
            }))
        }
        (policy, _, _) => policy,
    }
}

/// The `daemon-require-login` flag path inside `dir`. Its PRESENCE means the
/// operator opted the browser UI behind a login gate — including on a loopback
/// bind (ADR-0032 amendment §A). Path-explicit like the token/seed stores.
pub fn require_login_path_in(dir: &Path) -> PathBuf {
    dir.join("daemon-require-login")
}

/// Whether the daemon of `dir` requires a login: the flag is set, or a public
/// name is stored. A daemon the internet reaches is never open (ADR-0032 V2).
pub fn require_login_enabled_in(dir: &Path) -> bool {
    require_login_path_in(dir).exists() || has_public_name_in(dir)
}

/// Whether the store `dir` has a public name. One that does not read counts as
/// a name: read as absent, it would open the login.
pub fn has_public_name_in(dir: &Path) -> bool {
    match crate::listen::stored_public_names(&dir.join("daemon.toml")) {
        Ok(names) => !names.is_empty(),
        Err(e) => {
            tracing::warn!(error = format!("{e:#}"), "the public names do not read");
            true
        }
    }
}

/// Set or clear the require-login flag under `dir`. Enabling writes the marker
/// owner-only; disabling removes it (idempotent).
pub fn set_require_login_in(dir: &Path, enable: bool) -> Result<()> {
    set_marker(&require_login_path_in(dir), enable)
}

/// The `daemon-require-token` flag path inside `dir`. Its PRESENCE means a
/// loopback bind asks for the access token like a network bind does, because
/// an SSH tunnel from another computer arrives on 127.0.0.1 (ADR-0067 §5).
pub fn require_token_path_in(dir: &Path) -> PathBuf {
    dir.join("daemon-require-token")
}

/// Whether the require-token flag is set under `dir` (the file exists). An
/// error reading it is returned, never taken as "off": this flag gates auth.
pub fn require_token_enabled_in(dir: &Path) -> Result<bool> {
    let path = require_token_path_in(dir);
    path.try_exists()
        .with_context(|| format!("checking {}", path.display()))
}

/// Set or clear the require-token flag under `dir`, with the same marker
/// semantics as [`set_require_login_in`].
pub fn set_require_token_in(dir: &Path, enable: bool) -> Result<()> {
    set_marker(&require_token_path_in(dir), enable)
}

/// The `daemon-remote-images` flag path inside `dir`. Its PRESENCE means the
/// operator opted into images from other origins in the markdown preview: the
/// CSP `img-src` gains `https:` (ADR-0032 amendment §F).
pub fn remote_images_path_in(dir: &Path) -> PathBuf {
    dir.join("daemon-remote-images")
}

/// Whether the remote-images flag is set under `dir` (the file exists).
pub fn remote_images_enabled_in(dir: &Path) -> bool {
    remote_images_path_in(dir).exists()
}

/// Set or clear the remote-images flag under `dir`, with the same marker
/// semantics as [`set_require_login_in`].
pub fn set_remote_images_in(dir: &Path, enable: bool) -> Result<()> {
    set_marker(&remote_images_path_in(dir), enable)
}

/// The `daemon-web-content` flag path inside `dir`. Its PRESENCE means the
/// operator lets an HTML file that runs its scripts load scripts, styles and
/// fonts from the web (ADR-0089, amendment of 2026-11-16).
pub fn web_content_path_in(dir: &Path) -> PathBuf {
    dir.join("daemon-web-content")
}

/// Whether the web-content flag is set under `dir` (the file exists).
pub fn web_content_enabled_in(dir: &Path) -> bool {
    web_content_path_in(dir).exists()
}

/// Set or clear the web-content flag under `dir`, with the same marker
/// semantics as [`set_require_login_in`].
pub fn set_web_content_in(dir: &Path, enable: bool) -> Result<()> {
    set_marker(&web_content_path_in(dir), enable)
}

/// Write `path` owner-only (enable) or remove it idempotently (disable).
pub(crate) fn set_marker(path: &Path, enable: bool) -> Result<()> {
    if enable {
        if let Some(parent) = path.parent() {
            crate::owner_only::create_owner_only_dir(parent)?;
        }
        crate::owner_only::write_owner_only(path, b"1")
    } else {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).with_context(|| format!("removing {}", path.display())),
        }
    }
}

/// The two opt-in flags that [`compute_policy`] reads from disk: `login` puts
/// the browser UI behind a login on a loopback bind, `token` makes a loopback
/// bind demand the access token too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Requirements {
    pub login: bool,
    pub token: bool,
}

/// Compute the effective policy from the resolved inputs (ADR-0032 §4 +
/// amendment §A). A loopback bind is `Localhost` UNLESS the operator opted into
/// require-login AND a TOTP seed is armed, in which case it is gated (`Session`),
/// and an error with no token to sign the login. With `require_token` a loopback bind follows the
/// network rule instead (ADR-0067 §5). A network bind keeps the §4 rule:
/// `Bearer`, or `Session` once a seed is armed. Fails closed exactly where
/// `for_bind` does (a network bind with no token), and on a loopback bind
/// with `require_token` and no token.
pub fn compute_policy(
    bind_ip: IpAddr,
    credentials: Credentials,
    require: Requirements,
    epoch: epoch::SessionEpoch,
) -> Result<AuthPolicy> {
    compute_policy_with(bind_ip, credentials, require, Shared::with_epoch(epoch))
}

/// The credentials a policy is computed from, each as the store holds it:
/// the access token, the TOTP seed and the password hash.
pub struct Credentials {
    pub token: Option<String>,
    pub totp: Option<totp::Seed>,
    pub password: Option<password::Hash>,
}

/// Prints the variant only: the cookie and the bearer token are secret.
impl std::fmt::Debug for LoginOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            LoginOutcome::Ok { .. } => "Ok",
            LoginOutcome::BadCredential => "BadCredential",
            LoginOutcome::Replayed => "Replayed",
        })
    }
}

/// Prints the variant only: the bearer token and the session are secret.
impl std::fmt::Debug for AuthPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            AuthPolicy::Localhost => "Localhost",
            AuthPolicy::Bearer(_) => "Bearer",
            AuthPolicy::Session(_) => "Session",
            AuthPolicy::Closed => "Closed",
        })
    }
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials").finish_non_exhaustive()
    }
}

/// [`compute_policy`], with what a `Session` policy shares.
pub(super) fn compute_policy_with(
    bind_ip: IpAddr,
    credentials: Credentials,
    require: Requirements,
    shared: Shared,
) -> Result<AuthPolicy> {
    let Credentials {
        token,
        totp: seed,
        password,
    } = credentials;
    match AuthPolicy::for_bind(bind_ip, token.clone())? {
        AuthPolicy::Localhost if require.token => match token.filter(|t| !t.is_empty()) {
            Some(key) => Ok(upgrade_with(
                AuthPolicy::Bearer(key.clone()),
                Some(key),
                seed,
                password,
                shared,
            )),
            None => anyhow::bail!(
                "this daemon requires its access token also on 127.0.0.1, but none is set — \
                 run `ralphy daemon require-token on` to create one, or \
                 `ralphy daemon require-token off` to stop requiring it"
            ),
        },
        AuthPolicy::Localhost => match (require.login, seed) {
            (true, Some(seed)) => match token.filter(|t| !t.is_empty()) {
                Some(key) => Ok(AuthPolicy::Session(Arc::new(SessionAuth {
                    token: key,
                    totp: seed,
                    password,
                    epoch: shared.epoch,
                    revoked: shared.revoked,
                }))),
                None => anyhow::bail!(
                    "this daemon requires a login, but it has no access token to sign one — \
                     run `ralphy daemon setup` to create one"
                ),
            },
            // With the login on and no seed, the setup gate holds while the first-run
            // setup is pending, and `rebuild` refuses this policy after it.
            (true, None) | (false, _) => Ok(AuthPolicy::Localhost),
        },
        bearer @ AuthPolicy::Bearer(_) => Ok(upgrade_with(bearer, token, seed, password, shared)),
        decided @ (AuthPolicy::Session(_) | AuthPolicy::Closed) => Ok(decided),
    }
}

#[cfg(test)]
mod tests;
