//! The authenticator app under `/api/security/totp/*`: enroll, confirm and revoke.

use axum::extract::Form;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{
    apply_auth_change, confirm_totp_at, enroll_totp_at, revoke_totp_at, store_with_fresh_code,
    PUBLIC_NAME_NEEDS_LOGIN,
};
use crate::routes::now_unix;
use crate::{auth, totp};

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
