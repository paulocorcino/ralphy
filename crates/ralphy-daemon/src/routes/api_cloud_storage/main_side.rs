//! The routes a main daemon calls on its peer, to send the peer's vaults while the peer has
//! no connection of its own (ADR-0103 and ADR-0072 D8, amendments 2026-12-14):
//! `GET /api/cloud-storage/main/vaults`, `GET /api/cloud-storage/main/vault` and
//! `POST /api/cloud-storage/main/result`. Each takes only the bearer of a daemon: a page
//! session is refused, as for the Telegram claim.

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::CloudShared;
use crate::routes::api_telegram::is_machine_bearer;
use crate::routes::blocking_read;
use crate::vault::{self, NotRecorded, Withheld};

/// The largest body `POST /api/cloud-storage/main/result` reads (ADR-0072 D11): names, a
/// hash, a version name and the reason of a failure.
pub(super) const RESULT_BODY_MAX_BYTES: usize = 4 * 1024;

/// The host name of a daemon with no identity, as `vault::host_name` gives it.
const NO_IDENTITY_HOST: &str = "host";

/// What the three routes read.
#[derive(Clone)]
pub(crate) struct MainSide {
    pub(crate) c: CloudShared,
    pub(crate) registry_path: PathBuf,
    pub(crate) auth: Arc<crate::auth::AuthState>,
    pub(crate) identity: crate::identity::LiveIdentity,
}

impl MainSide {
    fn is_from_a_daemon(&self, headers: &HeaderMap) -> bool {
        let bearer = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        is_machine_bearer(&self.auth.policy(), bearer)
    }

    /// Whether this daemon sends by itself; asked off the runtime.
    fn own_connection(&self) -> bool {
        self.c
            .storage
            .as_deref()
            .is_some_and(vault::sends_by_itself)
    }
}

/// The checkout a main daemon names: a project, and an agent worktree of it.
#[derive(serde::Deserialize)]
pub(crate) struct VaultQuery {
    repo: String,
    #[serde(default)]
    checkout: Option<String>,
}

/// The body of `POST /api/cloud-storage/main/result`.
#[derive(serde::Deserialize)]
pub(crate) struct ResultBody {
    repo: String,
    #[serde(default)]
    checkout: Option<String>,
    #[serde(flatten)]
    result: vault::SendResult,
}

#[derive(serde::Serialize)]
struct ResultReply {
    state: vault::ListedState,
}

/// The root of the checkout `repo` and `checkout` name, in the registry at `registry_path`.
fn checkout_of(
    registry_path: &std::path::Path,
    repo: &str,
    checkout: Option<&String>,
) -> Option<PathBuf> {
    let payload = serde_json::json!({ "checkout": checkout });
    match vault::checkout_root(registry_path, repo, &payload) {
        Ok(root) => Some(root),
        Err(e) => {
            tracing::debug!(error = %e, "a main daemon named no checkout of this daemon");
            None
        }
    }
}

fn stopped() -> Response {
    tracing::warn!("a route for a main daemon stopped");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// `GET /api/cloud-storage/main/vaults`: the vault list of this daemon.
pub(crate) async fn vaults_route(m: MainSide, headers: HeaderMap) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let host = m
        .identity
        .current()
        .map_or_else(|| NO_IDENTITY_HOST.to_owned(), |i| i.name);
    let listed = blocking_read(move || {
        let own = m.own_connection();
        vault::vault_list(&m.registry_path, &m.c.store, own, &host)
    })
    .await;
    match listed {
        Some(Ok(list)) => Json(list).into_response(),
        Some(Err(e)) => {
            tracing::warn!(error = format!("{e:#}"), "the vault list was not read");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        None => stopped(),
    }
}

/// `GET /api/cloud-storage/main/vault?repo=<slug>[&checkout=<name>]`: the encrypted bytes of
/// that vault. 403 while the vault space is off or the vault is excluded; 409 while this
/// daemon has its own connection or for a closed version 1 vault; 404 for no such vault.
pub(crate) async fn vault_route(m: MainSide, headers: HeaderMap, query: VaultQuery) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let given = blocking_read(move || {
        let Some(root) = checkout_of(&m.registry_path, &query.repo, query.checkout.as_ref()) else {
            return Err(Withheld::NoVault);
        };
        vault::bytes_for_main(&root, &m.c.store, m.own_connection())
    })
    .await;
    match given {
        Some(Ok(bytes)) => Json(bytes).into_response(),
        Some(Err(withheld)) => withheld_status(withheld).into_response(),
        None => stopped(),
    }
}

fn withheld_status(withheld: Withheld) -> StatusCode {
    match withheld {
        Withheld::NoConsent => StatusCode::FORBIDDEN,
        Withheld::OwnConnection | Withheld::NoVaultId => StatusCode::CONFLICT,
        Withheld::NoVault => StatusCode::NOT_FOUND,
        Withheld::Disk(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "a vault was not read for a main daemon"
            );
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// `POST /api/cloud-storage/main/result`: what a send of the main daemon did, recorded as a
/// send of this daemon is. 409 when the checkout's vault has another vault id.
pub(crate) async fn result_route(m: MainSide, headers: HeaderMap, body: ResultBody) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let recorded = blocking_read(move || {
        let Some(root) = checkout_of(&m.registry_path, &body.repo, body.checkout.as_ref()) else {
            return Err(None);
        };
        vault::record_result(&root, &m.c.store, &body.result).map_err(Some)
    })
    .await;
    match recorded {
        Some(Ok(state)) => Json(ResultReply { state }).into_response(),
        Some(Err(None)) => StatusCode::NOT_FOUND.into_response(),
        Some(Err(Some(not))) => not_recorded_status(not).into_response(),
        None => stopped(),
    }
}

fn not_recorded_status(not: NotRecorded) -> StatusCode {
    match not {
        NotRecorded::OtherVault => StatusCode::CONFLICT,
        NotRecorded::BadResult => StatusCode::BAD_REQUEST,
        NotRecorded::Disk(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the result of a send was not recorded"
            );
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

#[cfg(test)]
mod tests;
