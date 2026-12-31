//! The `*_at` store helpers behind `/api/security/*`: path-explicit reads and
//! writes of the real enrolment files under the daemon store (`daemon-token`,
//! `daemon-totp`, `daemon-totp.pending`, `daemon-password`,
//! `daemon-require-login`, `daemon-remote-images`), so a test passes a tempdir
//! and the routes stay thin.

use std::path::Path;

use anyhow::{Context, Result};

use crate::sealed::{self, Closed, ProtectionLevel, KEPT};
use crate::{auth, password, totp};

/// The daemon's auth-state surface for the Security modal (issue #195): which
/// factors are enrolled in the REAL stores. `require_login` is the PERSISTED
/// `daemon-require-login` flag (ADR-0032 amendment §A): an operator opt-in that
/// gates the browser UI even on a loopback bind, no longer derived from the seed.
#[derive(serde::Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent fact of the reply the browser reads, not a state"
)]
pub(crate) struct SecurityState {
    pub(crate) token_set: bool,
    pub(crate) password_set: bool,
    pub(crate) totp_enrolled: bool,
    pub(crate) require_login: bool,
    /// The persisted `daemon-remote-images` flag (ADR-0032 amendment §F).
    pub(crate) remote_images: bool,
    /// The persisted `daemon-web-content` flag (ADR-0089).
    pub(crate) web_content: bool,
    /// Removing the authenticator app leaves every browser without access. Only the live auth
    /// state knows it, so the route fills it in.
    pub(crate) app_removal_locks_out: bool,
    /// An open daemon (no login) shares its host with a neighbor.
    pub(crate) neighbor_warning: bool,
    /// The factors that are set and do not open, each with its reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) unusable: Vec<String>,
    /// The protection level the daemon read at start (ADR-0109 D7); `null` before that.
    pub(crate) protection_level: Option<&'static str>,
    /// Each secret of the store that does not open, with its reason and its action.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) secrets_closed: Vec<String>,
}

/// Read the real store FILES under `dir` and report enrolment. Path-explicit (no
/// env reads) so tests pass a tempdir. `require_login` is now the PERSISTED flag
/// (ADR-0032 amendment §A), no longer derived from the seed.
pub(crate) fn security_state_at(dir: &Path) -> SecurityState {
    let mut unusable = Vec::new();
    let token = auth::load_token_from(&auth::token_path_in(dir));
    let seed = totp::load_seed_from(&totp::seed_path_in(dir));
    let password = password::load_from(&password::password_path_in(dir));
    let (token_set, password_set, totp_enrolled) = (
        is_set(token, &mut unusable),
        is_set(password, &mut unusable),
        is_set(seed, &mut unusable),
    );
    SecurityState {
        token_set,
        password_set,
        totp_enrolled,
        require_login: auth::require_login_enabled_in(dir),
        remote_images: auth::remote_images_enabled_in(dir),
        web_content: auth::web_content_enabled_in(dir),
        app_removal_locks_out: false,
        neighbor_warning: false,
        unusable,
        protection_level: KEPT.level_in(dir).map(ProtectionLevel::wire),
        secrets_closed: KEPT.closed_in(dir).iter().map(Closed::text).collect(),
    }
}

/// Whether a factor is set. One that does not open is set, and `unusable` says why it fails.
fn is_set<T>(factor: Result<Option<T>>, unusable: &mut Vec<String>) -> bool {
    match factor {
        Ok(value) => value.is_some(),
        Err(e) => {
            unusable.push(format!("{e:#}"));
            true
        }
    }
}

/// Begin enrolment: mint-once a PENDING TOTP seed under `dir` and return its
/// `otpauth://` URI + whether it was newly minted. The seed is NOT armed — it
/// gates nothing until [`confirm_totp_at`] verifies a code (ADR-0032 amendment
/// §C). The URI is shown once (QR + base32); a re-enrol before confirming
/// returns the SAME pending secret with `newly_minted=false`.
pub(crate) fn enroll_totp_at(dir: &Path) -> Result<(String, bool)> {
    let (seed, newly_minted) = totp::ensure_seed_at(&totp::pending_seed_path_in(dir))?;
    Ok((seed.otpauth_uri("ralphy", "daemon"), newly_minted))
}

/// Confirm a pending enrolment: verify `code` against the pending seed and, on
/// success, promote it to the live seed. Returns whether the code verified.
/// With the require-login marker on, a confirmed seed also mints the access
/// token if absent, as [`require_login_at`] does: the login it arms needs a
/// signing key, or a loopback bind would stay open (ADR-0102 D6).
pub(crate) fn confirm_totp_at(dir: &Path, code: &str, now: u64) -> Result<bool> {
    let confirmed = totp::confirm_pending_at(
        &totp::pending_seed_path_in(dir),
        &totp::seed_path_in(dir),
        code,
        now,
    )?;
    if confirmed && auth::require_login_enabled_in(dir) {
        auth::ensure_token_at(&auth::token_path_in(dir))?;
    }
    Ok(confirmed)
}

/// Why the login of a daemon with a public name cannot be removed (ADR-0032 V2).
pub(crate) const PUBLIC_NAME_NEEDS_LOGIN: &str = "this daemon has a public name, so the login \
     stays on. To remove the name, run `ralphy daemon install --no-allowed-host` on its computer";

/// Revoke enrolment: delete the live seed, any in-flight pending seed, and the
/// anti-replay last-step marker, so an abandoned enrolment leaves nothing behind
/// (ADR-0032 amendment §C/§D). Removing a live seed turns the required login off first: a login
/// that is on with no seed lets nobody in.
pub(crate) fn revoke_totp_at(dir: &Path) -> Result<()> {
    let seed = totp::seed_path_in(dir);
    let armed = seed
        .try_exists()
        .with_context(|| format!("checking {}", seed.display()))?;
    if armed && auth::has_public_name_in(dir) {
        anyhow::bail!(PUBLIC_NAME_NEEDS_LOGIN);
    }
    let login = armed && auth::require_login_enabled_in(dir);
    if login {
        auth::set_require_login_in(dir, false)?;
    }
    if let Err(e) = totp::revoke_seed_at(&seed) {
        if login {
            auth::set_require_login_in(dir, true).context("putting the required login back")?;
        }
        return Err(e);
    }
    totp::revoke_seed_at(&totp::pending_seed_path_in(dir))?;
    auth::set_marker(&totp::last_step_path_in(dir), false)
}

/// Set (non-empty) or clear (empty/absent) the optional password under `dir`;
/// return whether a password is now enrolled.
pub(crate) fn set_password_at(dir: &Path, password: Option<&str>) -> Result<bool> {
    let path = password::password_path_in(dir);
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        password::save_to(&password::Hash::hash_password(pw), &path)?;
        Ok(true)
    } else {
        password::clear_at(&path)?;
        Ok(false)
    }
}

/// Remint the access token under `dir`, overwriting any prior. The token is
/// never echoed — only its rotation is reported.
pub(crate) fn remint_token_at(dir: &Path) -> Result<()> {
    replace_token_at(dir, drop)
}

/// Replace the access token under `dir`: save a new one, give it to `in_use`, then record that
/// the token of the first sealing was replaced. A token that is not saved goes nowhere.
pub(crate) fn replace_token_at(dir: &Path, in_use: impl FnOnce(String)) -> Result<()> {
    let token = auth::generate_token();
    auth::save_token_to(&token, &auth::token_path_in(dir))?;
    in_use(token);
    if let Err(e) = sealed::token_replaced(dir) {
        let error = format!("{e:#}");
        tracing::warn!(
            error,
            "the new daemon token is not recorded; the next start replaces it again"
        );
    }
    Ok(())
}

/// The require-login gate (ADR-0032 amendment §A): persist the operator's choice
/// as the `daemon-require-login` flag. Enabling demands an armed TOTP seed
/// (`Err("totp not enrolled")` otherwise) and MINTS the access token if absent —
/// gating a loopback bind needs a signing key, and machine clients then use it as
/// a bearer. Disabling just clears the flag.
pub(crate) fn require_login_at(dir: &Path, enable: bool) -> Result<()> {
    if enable {
        if totp::load_seed_from(&totp::seed_path_in(dir))?.is_none() {
            anyhow::bail!("totp not enrolled");
        }
        // The live policy would stay open on a password that does not open.
        password::load_from(&password::password_path_in(dir))?;
        // Ensure a signing key exists (mint-once) so the gate can sign cookies —
        // a loopback bind may never have minted one.
        auth::ensure_token_at(&auth::token_path_in(dir))?;
    } else if auth::has_public_name_in(dir) {
        anyhow::bail!(PUBLIC_NAME_NEEDS_LOGIN);
    }
    auth::set_require_login_in(dir, enable)
}
