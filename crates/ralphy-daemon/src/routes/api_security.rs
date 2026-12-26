//! Login, logout, the session state and `/api/security/*` (docs/adr/0032
//! amendment): every mutation of the auth posture. Login and the session state
//! live in [`session`], the `*_at` store helpers in [`store`], the step-up
//! factor checks in [`step_up`].

use std::path::PathBuf;

use axum::extract::Form;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Json;
use axum::Router;

use super::now_unix;
use super::RouterShared;
use crate::{auth, cookie, release, totp};

mod loosen;
mod session;
pub(super) mod step_up;
mod store;

pub(crate) use loosen::*;
pub(crate) use session::*;
pub(crate) use store::*;

/// `GET /api/security/state`: the real enrolment state (gated by `require_auth`;
/// not in the login allowlist).
pub(crate) async fn security_state_route(
    search: std::sync::Arc<crate::neighbors::NeighborSearch>,
    watch: std::sync::Arc<crate::neighbors::NeighborWatch>,
    state: std::sync::Arc<auth::AuthState>,
) -> Response {
    let dir = match auth::store_dir() {
        Ok(dir) => dir,
        Err(e) => {
            tracing::warn!(error = %e, "failed to resolve the daemon store for security state");
            return (StatusCode::INTERNAL_SERVER_ERROR, "store unavailable").into_response();
        }
    };
    let mut reply = security_state_at(&dir);
    if matches!(state.policy(), auth::AuthPolicy::Localhost) {
        reply.neighbor_warning = !search.list().await.is_empty();
        if watch.noticed(reply.neighbor_warning) {
            tracing::warn!("{}", crate::neighbors::NEIGHBOR_LOG_LINE);
        }
    }
    Json(reply).into_response()
}

/// The `GET /api/security/state` handler with its search, watch and auth state.
fn security_state_get(s: &RouterShared) -> axum::routing::MethodRouter {
    let search = std::sync::Arc::clone(&s.neighbors);
    let watch = std::sync::Arc::new(crate::neighbors::NeighborWatch::default());
    let state = std::sync::Arc::clone(&s.auth);
    get(move || {
        security_state_route(
            std::sync::Arc::clone(&search),
            std::sync::Arc::clone(&watch),
            std::sync::Arc::clone(&state),
        )
    })
}

/// `POST /api/security/totp/enroll`: mint-once the seed and return the one-time
/// `otpauth://` URI + `newly_minted`.
pub(crate) async fn security_totp_enroll_route() -> Response {
    match auth::store_dir().and_then(|dir| enroll_totp_at(&dir)) {
        Ok((uri, newly_minted)) => {
            Json(serde_json::json!({ "uri": uri, "newly_minted": newly_minted })).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to enroll a TOTP seed");
            (StatusCode::INTERNAL_SERVER_ERROR, "enroll failed").into_response()
        }
    }
}

/// The `POST /api/security/totp/confirm` body: the live 6-digit code proving the
/// operator scanned the pending QR, and a `current` code of the live seed that
/// it replaces, when one is armed (step-up, amendment E).
#[derive(serde::Deserialize)]
pub(crate) struct ConfirmForm {
    pub(crate) code: String,
    pub(crate) current: Option<String>,
}

/// `POST /api/security/totp/confirm`: verify `code` against the pending seed and
/// arm it on success. `200 {confirmed}` either way; a wrong code is
/// `confirmed:false` (not an error) so the UI can prompt a retry. On a successful
/// arm the live policy is rebuilt (a promotion takes effect if require-login is
/// already on).
pub(crate) fn security_totp_confirm_route(
    state: &auth::AuthState,
    Form(form): Form<ConfirmForm>,
) -> Response {
    let dir = match store_with_fresh_code(state, form.current.as_deref()) {
        Ok(dir) => dir,
        Err(refused) => return *refused,
    };
    match confirm_totp_at(&dir, &form.code, now_unix()) {
        Ok(confirmed) => {
            if confirmed {
                apply_auth_change(state, false);
            }
            Json(serde_json::json!({ "confirmed": confirmed })).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to confirm the TOTP enrolment");
            (StatusCode::INTERNAL_SERVER_ERROR, "confirm failed").into_response()
        }
    }
}

/// The `POST /api/security/totp/revoke` body: the current 6-digit code when a
/// live seed is armed (step-up, amendment E); nothing while only a pending
/// enrolment exists (cancelling one costs nothing — it never gated anything).
#[derive(serde::Deserialize)]
pub(crate) struct RevokeForm {
    pub(crate) code: Option<String>,
}

/// `POST /api/security/totp/revoke`: delete the live AND pending seeds (mint-once
/// posture). Rebuilds the policy (demoting a gated bind) and invalidates live
/// sessions — revoking the factor must drop anyone it authorized. On a loopback
/// bind with require-login this is the whole gate going away ([`revoke_totp_at`]
/// turns it off), so it costs a fresh code. Lost the authenticator? Stop the
/// daemon, delete `daemon-totp` in the store and run `ralphy daemon setup` on
/// the host — the operator's own machine is the recovery path, not this route.
pub(crate) fn security_totp_revoke_route(
    state: &auth::AuthState,
    Form(form): Form<RevokeForm>,
) -> Response {
    let dir = match store_with_fresh_code(state, form.code.as_deref()) {
        Ok(dir) => dir,
        Err(refused) => return *refused,
    };
    if auth::has_public_name_in(&dir) && totp::seed_path_in(&dir).exists() {
        return (StatusCode::CONFLICT, PUBLIC_NAME_NEEDS_LOGIN).into_response();
    }
    match revoke_totp_at(&dir) {
        Ok(()) => {
            apply_auth_change(state, true);
            Json(serde_json::json!({ "revoked": true })).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to revoke the TOTP seed");
            // A part of it can be done: the live policy follows the store.
            apply_auth_change(state, false);
            (StatusCode::INTERNAL_SERVER_ERROR, "revoke failed").into_response()
        }
    }
}

/// The `POST /api/security/password` body: a non-empty `password` sets it, an
/// EMPTY one clears it, and an ABSENT one is a `400` — the field is the
/// operator's explicit intent, and a body that forgot it must not silently
/// remove the factor (amendment E). `current` is the enrolled password, demanded
/// whenever one exists.
#[derive(serde::Deserialize)]
pub(crate) struct PasswordForm {
    pub(crate) password: Option<String>,
    pub(crate) current: Option<String>,
}

/// `POST /api/security/password`: set or clear the optional password factor.
/// Rebuilds the policy (the `Session` carries the new/absent password) and
/// invalidates live sessions so they re-authenticate under the changed factor.
/// Changing or clearing an enrolled password costs the current one; the
/// first-time set is free (bootstrap).
pub(crate) fn security_password_route(
    state: &auth::AuthState,
    Form(form): Form<PasswordForm>,
) -> Response {
    let Some(password) = form.password.as_deref() else {
        return (StatusCode::BAD_REQUEST, "password field required").into_response();
    };
    let dir = match auth::store_dir() {
        Ok(dir) => dir,
        Err(e) => return store_unavailable(&e),
    };
    if let Err(refused) = step_up::require_current_password(state, &dir, form.current.as_deref()) {
        return refused.into_response();
    }
    match set_password_at(&dir, Some(password)) {
        Ok(password_set) => {
            apply_auth_change(state, true);
            Json(serde_json::json!({ "password_set": password_set })).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to update the password");
            (StatusCode::INTERNAL_SERVER_ERROR, "password update failed").into_response()
        }
    }
}

/// The `POST /api/security/token/remint` body: the current 6-digit code when a
/// live seed is armed (step-up, amendment E).
#[derive(serde::Deserialize)]
pub(crate) struct RemintForm {
    pub(crate) code: Option<String>,
}

/// `POST /api/security/token/remint`: rotate the access token (never echoed).
/// The token is the cookie signing key, so rebuild the policy under the new key
/// and invalidate live sessions — a re-mint logs everyone out (amendment §B),
/// now IMMEDIATELY rather than at next restart. Costs a fresh code when TOTP is
/// armed: an ambient session must not be able to rotate the key it rides on.
pub(crate) fn security_token_remint_route(
    state: &auth::AuthState,
    Form(form): Form<RemintForm>,
) -> Response {
    let dir = match store_with_fresh_code(state, form.code.as_deref()) {
        Ok(dir) => dir,
        Err(refused) => return *refused,
    };
    match remint_token_at(&dir) {
        Ok(()) => {
            apply_auth_change(state, true);
            Json(serde_json::json!({ "reminted": true })).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to remint the access token");
            (StatusCode::INTERNAL_SERVER_ERROR, "remint failed").into_response()
        }
    }
}

/// The `POST /api/release/watch` body: the desired watch state.
#[derive(serde::Deserialize)]
pub(crate) struct ReleaseWatchForm {
    pub(crate) enable: bool,
}

/// `POST /api/release/watch`: turn the release watch on or off.
///
/// Writes the marker the poll reads, so the answer takes effect on the next
/// tick without a restart. Idempotent both ways, like the require-login toggle
/// it is modelled on.
pub(crate) async fn release_watch_route(
    store: Option<PathBuf>,
    Form(form): Form<ReleaseWatchForm>,
) -> Response {
    let Some(dir) = store else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "store unavailable").into_response();
    };
    match release::set_watch_disabled_in(&dir, !form.enable) {
        Ok(()) => Json(serde_json::json!({ "enabled": form.enable })).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "failed to set the release watch state");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not write the flag",
            )
                .into_response()
        }
    }
}

/// The `POST /api/security/require-login` body: the desired toggle state, and
/// the current 6-digit code when DISABLING (step-up, amendment E).
#[derive(serde::Deserialize)]
pub(crate) struct RequireLoginForm {
    pub(crate) enable: bool,
    pub(crate) code: Option<String>,
}

/// `POST /api/security/require-login`: persist the operator's gate choice
/// (amendment §A). Enabling without an armed TOTP seed is refused (`400`, AC4);
/// enabling mints a signing token if absent. Either way the policy is rebuilt so
/// the gate engages/lifts IMMEDIATELY, and live sessions are invalidated (turning
/// the gate on logs the browser off; turning it off re-issues cleanly). Turning
/// it OFF costs a fresh code — that is the gate itself being lowered; turning it
/// on stays free.
pub(crate) fn security_require_login_route(
    state: &auth::AuthState,
    Form(form): Form<RequireLoginForm>,
) -> Response {
    let dir = match auth::store_dir() {
        Ok(dir) => dir,
        Err(e) => return store_unavailable(&e),
    };
    if !form.enable {
        if let Err(refused) = step_up::may_lift_login(state, &dir, form.code.as_deref()) {
            return *refused;
        }
    }
    match require_login_at(&dir, form.enable) {
        Ok(()) => {
            if form.enable {
                if let Err(refused) = login_took_effect(state, &dir) {
                    return *refused;
                }
            }
            apply_auth_change(state, true);
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

/// A login that was turned on and cannot start is turned off again: the live policy would stay
/// open while the setting says "on".
fn login_took_effect(state: &auth::AuthState, dir: &std::path::Path) -> Result<(), Box<Response>> {
    let Err(e) = state.rebuild_in(dir) else {
        return Ok(());
    };
    tracing::warn!(error = format!("{e:#}"), "the login could not be turned on");
    if let Err(e) = auth::set_require_login_in(dir, false) {
        tracing::warn!(
            error = format!("{e:#}"),
            "the login setting could not be put back"
        );
    }
    Err(Box::new(StatusCode::INTERNAL_SERVER_ERROR.into_response()))
}

/// The `POST /api/security/logins/revoke` body: the login ID to revoke.
#[derive(serde::Deserialize)]
pub(crate) struct RevokeLoginForm {
    pub(crate) login: String,
}

/// `POST /api/security/logins/revoke`: put one login on the revoked-login
/// list, so its cookies are refused from the next request on, and push
/// `logins.dirty`. A malformed ID is a `400`; a failed write is a `500` and
/// changes nothing. No step-up: a revoke only takes access away. A login may
/// revoke itself.
pub(crate) fn security_logins_revoke_route(
    state: &auth::AuthState,
    pushes: &tokio::sync::broadcast::Sender<super::Push>,
    Form(form): Form<RevokeLoginForm>,
) -> Response {
    let Some(login) = cookie::LoginId::parse(&form.login) else {
        return (StatusCode::BAD_REQUEST, "not a login ID").into_response();
    };
    match state.revoke_login(login, now_unix()) {
        Ok(()) => {
            super::push(pushes, super::Push::Logins);
            Json(serde_json::json!({ "revoked": true })).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to write the revoked-login list");
            (StatusCode::INTERNAL_SERVER_ERROR, "revoke failed").into_response()
        }
    }
}

/// The store directory, once the caller proved a fresh TOTP code; the reply
/// that refuses, when the store cannot be resolved or the code is not fresh.
fn store_with_fresh_code(
    state: &auth::AuthState,
    code: Option<&str>,
) -> Result<PathBuf, Box<Response>> {
    let dir = auth::store_dir().map_err(|e| Box::new(store_unavailable(&e)))?;
    step_up::require_fresh_totp(state, &dir, code, now_unix())
        .map_err(|refused| Box::new(refused.into_response()))?;
    Ok(dir)
}

/// The one answer to a store that cannot be resolved, shared by every mutation
/// that needs the directory BEFORE it can decide anything.
fn store_unavailable(e: &anyhow::Error) -> Response {
    tracing::warn!(error = %e, "failed to resolve the daemon store");
    (StatusCode::INTERNAL_SERVER_ERROR, "store unavailable").into_response()
}

/// Apply a security mutation to the LIVE auth state: rebuild the policy from disk
/// so the change takes effect without a restart (amendment §A), and — when
/// `invalidate` — bump the session epoch to drop outstanding cookies (§B).
/// Failures are logged, never fatal to the request that triggered them (the store
/// write already succeeded; a stale in-memory policy self-heals on restart).
pub(crate) fn apply_auth_change(state: &auth::AuthState, invalidate: bool) {
    if let Err(e) = state.rebuild() {
        tracing::warn!(error = %e, "failed to rebuild the live auth policy");
    }
    if invalidate {
        if let Err(e) = state.invalidate_sessions() {
            tracing::warn!(error = %e, "failed to invalidate sessions");
        }
    }
}

/// `GET /api/session`. It is allowlisted pre-login, so an unauthenticated caller
/// reads it: the avatar is the only identity it may carry (see
/// [`SessionState::avatar`]).
fn session_state_get(s: &RouterShared) -> axum::routing::MethodRouter {
    let auth = std::sync::Arc::clone(&s.auth);
    let identity = s.identity.clone();
    let setup_dir = super::api_setup::setup_store(&s.registry_path);
    get(move |headers: axum::http::HeaderMap| {
        let avatar = identity.current().map(|i| i.avatar);
        std::future::ready(session_state_route(
            &auth,
            setup_dir.as_deref(),
            avatar,
            &headers,
        ))
    })
}

/// Login, logout, the login card's session state, and `/api/security/*`.
pub(crate) fn security_routes(s: &RouterShared) -> Router {
    let auth = &s.auth;
    Router::new()
        .route(
            "/api/login",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |headers: axum::http::HeaderMap, form: Form<LoginForm>| {
                    std::future::ready(login_submit(&auth, &headers, form))
                }
            }),
        )
        .route("/api/session", session_state_get(s))
        .route(
            "/api/logout",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |headers: axum::http::HeaderMap| {
                    std::future::ready(logout_route(&auth, &headers))
                }
            }),
        )
        .route("/api/security/state", security_state_get(s))
        .route(
            "/api/security/totp/enroll",
            post(security_totp_enroll_route),
        )
        .route(
            "/api/security/totp/confirm",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |form: Form<ConfirmForm>| {
                    std::future::ready(security_totp_confirm_route(&auth, form))
                }
            }),
        )
        .route(
            "/api/security/totp/revoke",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |form: Form<RevokeForm>| {
                    std::future::ready(security_totp_revoke_route(&auth, form))
                }
            }),
        )
        .route(
            "/api/security/password",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |form: Form<PasswordForm>| {
                    std::future::ready(security_password_route(&auth, form))
                }
            }),
        )
        .route(
            "/api/security/token/remint",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |form: Form<RemintForm>| {
                    std::future::ready(security_token_remint_route(&auth, form))
                }
            }),
        )
        .route(
            "/api/security/require-login",
            post({
                let auth = std::sync::Arc::clone(auth);
                move |form: Form<RequireLoginForm>| {
                    std::future::ready(security_require_login_route(&auth, form))
                }
            }),
        )
        .route(
            "/api/security/remote-images",
            loosen_route(auth, Loosening::RemoteImages),
        )
        .route(
            "/api/security/web-content",
            loosen_route(auth, Loosening::WebContent),
        )
        .route(
            "/api/security/logins/revoke",
            post({
                let auth = std::sync::Arc::clone(auth);
                let pushes = s.pushes.clone();
                move |form: Form<RevokeLoginForm>| {
                    std::future::ready(security_logins_revoke_route(&auth, &pushes, form))
                }
            }),
        )
}
