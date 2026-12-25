//! The replacement of the daemon token after the first sealing (ADR-0109 D6). A plain copy of
//! the token can exist, so the first request of a signed-in browser replaces it, and the reply
//! gives that browser a cookie of the new token. Every other login signs in again.

use std::sync::Arc;
use std::time::Duration;

use axum::http::{header, HeaderMap};

use crate::auth::{AuthState, OLD_COOKIE_SECS};
use crate::cookie::LoginId;
use crate::routes::api_security::replace_token_at;
use crate::routes::now_unix;

/// Whether a request with a valid session cookie and `headers` replaces the token. An upgrade
/// to a socket does not: a page can open one again on its own at any time.
pub(super) fn starts_with(state: &AuthState, headers: &HeaderMap) -> bool {
    state.token_waits() && !headers.contains_key(header::UPGRADE)
}

/// Replace the token for the login `by`, or wait for the request that does it now. The work goes
/// on when the browser leaves.
pub(super) async fn run(state: &Arc<AuthState>, by: LoginId) {
    let state = Arc::clone(state);
    let ran = tokio::task::spawn_blocking(move || {
        if let Some(number) = replace(&state, by) {
            tokio::spawn(forget_when_over(state, number));
        }
    })
    .await;
    if let Err(e) = ran {
        tracing::warn!(error = %e, "replacing the daemon token did not complete");
    }
}

/// Erases the old cookie of the replacement `number` when its 60 seconds are over.
async fn forget_when_over(state: Arc<AuthState>, number: u64) {
    tokio::time::sleep(Duration::from_secs(OLD_COOKIE_SECS)).await;
    state.forget_old_cookie(number);
}

/// The number of the replacement when this call replaced the token. A failure changes nothing:
/// the old token works on, and the next start tries again.
pub(crate) fn replace(state: &AuthState, by: LoginId) -> Option<u64> {
    let turn = state.token_turn()?;
    let mut number = None;
    let replaced = replace_token_at(turn.store(), |token| {
        number = Some(turn.put_in_use(token, by, now_unix()));
    });
    match &replaced {
        Ok(()) => tracing::info!("replaced the daemon token after the first sealing"),
        Err(e) => tracing::warn!(
            error = format!("{e:#}"),
            "the daemon token could not be replaced; the next start tries again"
        ),
    }
    number.filter(|_| replaced.is_ok())
}

#[cfg(test)]
mod tests;
