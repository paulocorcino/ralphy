//! The browser-session credentials of a hardened network bind and their checks.

use std::sync::{Arc, PoisonError};

use super::{AuthPolicy, AuthState, LoginOutcome, RevokedLogins};
use crate::{cookie, epoch, password, totp};

/// The browser-session credentials for a hardened network bind (issue #179): the
/// signing-key token, the enrolled TOTP seed, and an OPTIONAL password. Held
/// behind an `Arc` in [`AuthPolicy::Session`](super::AuthPolicy::Session) so
/// the policy stays cheap to clone.
pub struct SessionAuth {
    /// The daemon access token — doubles as the machine bearer AND the cookie
    /// signing key. One secret, two roles (ADR-0032 §4, stateless-cookie).
    pub token: String,
    /// The enrolled TOTP seed (the core login factor).
    pub totp: totp::Seed,
    /// An optional password (defense-in-depth); `None` when the operator did not
    /// enrol one.
    pub password: Option<password::Hash>,
    /// The live session epoch mixed into every cookie (ADR-0032 amendment §B):
    /// bumping it invalidates all outstanding cookies at once.
    pub epoch: epoch::SessionEpoch,
    /// The revoked-login list, shared with the [`AuthState`](super::AuthState)
    /// that revokes: a cookie of a login on it is refused.
    pub revoked: RevokedLogins,
}

/// What the operator typed at the login: the TOTP code, and the password
/// when one is asked for.
#[derive(Clone, Copy)]
pub struct LoginAttempt<'a> {
    pub code: &'a str,
    pub password: Option<&'a str>,
}

/// How long the old cookie of the login that replaced the token still works, in seconds: the
/// other requests that the page had sent by then carry it (ADR-0109 D6).
pub(crate) const OLD_COOKIE_SECS: u64 = 60;

/// The one old cookie that works after a replacement of the token. It is only in memory.
pub(super) struct OldCookie {
    pub(super) token: String,
    /// The login that replaced the token.
    pub(super) login: cookie::LoginId,
    pub(super) until: u64,
    /// The replacement that left it.
    pub(super) number: u64,
}

/// Prints no field: the token, the seed and the password hash are secret.
impl std::fmt::Debug for SessionAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionAuth").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for LoginAttempt<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginAttempt").finish_non_exhaustive()
    }
}

impl SessionAuth {
    /// Whether a `Cookie:` header carries a valid, unexpired session cookie
    /// `name` signed by this daemon's token AT THE CURRENT EPOCH.
    pub fn cookie_valid(&self, name: &str, cookie_header: Option<&str>, now: u64) -> bool {
        self.cookie_login(name, cookie_header, now).is_some()
    }

    /// The login ID of a valid, unexpired session cookie `name` in a `Cookie:`
    /// header, signed by this daemon's token at the current epoch, of a login
    /// that was not revoked; `None` otherwise.
    pub fn cookie_login(
        &self,
        name: &str,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<cookie::LoginId> {
        self.live_claims(name, cookie_header, now).map(|c| c.login)
    }

    /// The claims of a cookie that [`cookie_login`](Self::cookie_login) accepts.
    fn live_claims(
        &self,
        name: &str,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<cookie::Claims> {
        self.claims_under(&self.token, name, cookie_header, now)
    }

    /// The claims of a cookie signed by `token`, at the current epoch, of a login that was not
    /// revoked.
    fn claims_under(
        &self,
        token: &str,
        name: &str,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<cookie::Claims> {
        let value = cookie::from_cookie_header(name, cookie_header)?;
        let claims = cookie::verify_claims(token, self.epoch.get(), &value, now)?;
        (!self.revoked.contains(&claims.login)).then_some(claims)
    }

    /// Attempt a login with anti-replay (amendment §D). The TOTP `code` must match
    /// a step (±1) that is STRICTLY newer than `last_step`, AND — when a password
    /// is enrolled — `password` must match. `kind` is the session length the
    /// operator chose ("keep me signed in" → `Remembered`); it changes only the
    /// cookie's lifetime, never the rigor of the check. Returns the outcome; on
    /// success the caller persists `step` (the new last-consumed step) and sends
    /// `cookie` with the `Max-Age` of `kind`.
    pub fn login_checked(
        &self,
        attempt: LoginAttempt<'_>,
        kind: cookie::SessionKind,
        now: u64,
        last_step: Option<u64>,
    ) -> LoginOutcome {
        let LoginAttempt { code, password } = attempt;
        let Some(step) = self.totp.matched_step(code, now, 1) else {
            return LoginOutcome::BadCredential;
        };
        if let Some(last) = last_step {
            if step <= last {
                return LoginOutcome::Replayed;
            }
        }
        if let Some(expected) = &self.password {
            match password {
                Some(pw) if expected.verify(pw) => {}
                _ => return LoginOutcome::BadCredential,
            }
        }
        let iat = now;
        let login = cookie::LoginId::mint();
        let cookie = cookie::sign(
            &self.token,
            self.epoch.get(),
            &cookie::Claims {
                iat,
                exp: cookie::slide_exp(kind, iat, now),
                kind,
                login,
            },
        );
        LoginOutcome::Ok {
            cookie,
            kind,
            step,
            login,
        }
    }

    /// Credential-only login (no anti-replay, standard length): a thin wrapper
    /// over [`login_checked`](Self::login_checked) returning just the cookie.
    /// Kept for callers/tests that don't thread the last-step store.
    pub fn login(&self, code: &str, password: Option<&str>, now: u64) -> Option<String> {
        match self.login_checked(
            LoginAttempt { code, password },
            cookie::SessionKind::Standard,
            now,
            None,
        ) {
            LoginOutcome::Ok { cookie, .. } => Some(cookie),
            LoginOutcome::BadCredential | LoginOutcome::Replayed => None,
        }
    }

    /// For an authorized session cookie `name`, the re-issued cookie value (and its kind,
    /// for the `Max-Age`) when idle-slide moves `exp` at least the kind's
    /// hysteresis forward (amendment §D), else `None`. Preserves `iat`, the
    /// kind and the login ID, so the absolute cap is never extended and the
    /// re-issued cookie still belongs to the same login.
    pub fn slide_cookie(
        &self,
        name: &str,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<(String, cookie::SessionKind)> {
        let claims = self.live_claims(name, cookie_header, now)?;
        let new_exp = cookie::slide_exp(claims.kind, claims.iat, now);
        if new_exp.saturating_sub(claims.exp) < claims.kind.slide_min_secs() {
            return None;
        }
        Some(self.reissue(&claims, now))
    }

    /// A cookie of the same login, issue time and kind as `claims`, signed by the token of now,
    /// and its kind.
    fn reissue(&self, claims: &cookie::Claims, now: u64) -> (String, cookie::SessionKind) {
        let claims = cookie::Claims {
            iat: claims.iat,
            exp: cookie::slide_exp(claims.kind, claims.iat, now),
            kind: claims.kind,
            login: claims.login,
        };
        let value = cookie::sign(&self.token, self.epoch.get(), &claims);
        (value, claims.kind)
    }

    /// This session, signed by `token`.
    pub(super) fn with_token(&self, token: String) -> SessionAuth {
        SessionAuth {
            token,
            totp: self.totp.clone(),
            password: self.password.clone(),
            epoch: self.epoch.clone(),
            revoked: self.revoked.clone(),
        }
    }
}

impl AuthState {
    /// The login of the session cookie in `cookie_header`: a cookie of the token of now, or the
    /// old one that still works after a replacement.
    pub(crate) fn cookie_login(
        &self,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<cookie::LoginId> {
        let session = self.session()?;
        session
            .cookie_login(&self.cookie_names.session, cookie_header, now)
            .or_else(|| Some(self.old_claims(&session, cookie_header, now)?.login))
    }

    /// The cookie, with its kind, that the reply to a request with `cookie_header` sets: one for
    /// an old cookie that still works, and one when the idle limit moved far enough.
    pub(crate) fn renewed_cookie(
        &self,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<(String, cookie::SessionKind)> {
        let session = self.session()?;
        session
            .slide_cookie(&self.cookie_names.session, cookie_header, now)
            .or_else(|| {
                let claims = self.old_claims(&session, cookie_header, now)?;
                Some(session.reissue(&claims, now))
            })
    }

    /// Erase the old cookie that the replacement numbered `number` left. A later replacement
    /// has its own number, so an earlier timer never erases its cookie.
    pub(crate) fn forget_old_cookie(&self, number: u64) {
        let mut old = self
            .token
            .old_cookie
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if old.as_ref().is_some_and(|old| old.number == number) {
            *old = None;
        }
    }

    /// Whether nobody can sign in, because a login secret does not open yet.
    pub(crate) fn is_closed(&self) -> bool {
        matches!(self.policy(), AuthPolicy::Closed)
    }

    /// The session of the live policy, when it is one.
    pub(super) fn session(&self) -> Option<Arc<SessionAuth>> {
        match self.policy() {
            AuthPolicy::Session(session) => Some(session),
            AuthPolicy::Localhost | AuthPolicy::Bearer(_) | AuthPolicy::Closed => None,
        }
    }

    fn old_claims(
        &self,
        session: &SessionAuth,
        cookie_header: Option<&str>,
        now: u64,
    ) -> Option<cookie::Claims> {
        let old = self
            .token
            .old_cookie
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let old = old.as_ref().filter(|old| now < old.until)?;
        session
            .claims_under(&old.token, &self.cookie_names.session, cookie_header, now)
            .filter(|claims| claims.login == old.login)
    }
}
