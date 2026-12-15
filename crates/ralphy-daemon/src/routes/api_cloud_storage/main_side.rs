//! The routes a main daemon calls on its peer, to send the peer's vaults while the peer has
//! no connection of its own (ADR-0103 and ADR-0072 D8, amendments 2026-12-14):
//! `POST /api/cloud-storage/main` (the cloud claim), `GET /api/cloud-storage/main/vaults`,
//! `GET /api/cloud-storage/main/vault` and `POST /api/cloud-storage/main/result`. Each takes
//! only the bearer of a daemon: a page session is refused, as for the Telegram claim. Only
//! the holder of the claim gets the bytes and posts a result.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::CloudShared;
use crate::main_claim::SharedClaim;
use crate::routes::api_telegram::{is_machine_bearer, main_id_is_valid};
use crate::routes::blocking_read;
use crate::vault::{self, NotRecorded, Withheld};

/// The largest body `POST /api/cloud-storage/main/result` reads (ADR-0072 D11): names, a
/// hash, a version name and the reason of a failure.
pub(super) const RESULT_BODY_MAX_BYTES: usize = 4 * 1024;

/// The largest body `POST /api/cloud-storage/main` reads (ADR-0072 D11): one daemon id.
pub(super) const CLAIM_BODY_MAX_BYTES: usize = 256;

/// The host name of a daemon with no identity, as `vault::host_name` gives it.
pub(super) const NO_IDENTITY_HOST: &str = "host";

/// What the three routes read.
#[derive(Clone)]
pub(crate) struct MainSide {
    pub(crate) c: CloudShared,
    pub(crate) registry_path: PathBuf,
    pub(crate) auth: Arc<crate::auth::AuthState>,
    pub(crate) identity: crate::identity::LiveIdentity,
    /// The cloud claim of a main daemon on this daemon.
    pub(crate) claim: SharedClaim,
}

impl MainSide {
    pub(super) fn is_from_a_daemon(&self, headers: &HeaderMap) -> bool {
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

    /// Whether the cloud claim of `main` holds now.
    fn holds(&self, main: &str) -> bool {
        crate::main_claim::holder_at(&self.claim, SystemTime::now()).as_deref() == Some(main)
    }
}

/// The body of `POST /api/cloud-storage/main`.
#[derive(serde::Deserialize)]
pub(crate) struct ClaimBody {
    daemon_id: String,
}

/// The reply of the cloud claim: the holder, or why the peer refuses every main daemon.
#[derive(serde::Serialize)]
#[serde(untagged)]
enum ClaimReply {
    Held { held_by: String },
    Refused { reason: ClaimRefusal },
}

#[derive(serde::Serialize)]
#[serde(rename_all = "kebab-case")]
enum ClaimRefusal {
    /// This daemon sends its vaults by itself.
    OwnConnection,
}

/// The checkout a main daemon names: a project, and an agent worktree of it.
#[derive(serde::Deserialize)]
pub(crate) struct VaultQuery {
    repo: String,
    #[serde(default)]
    checkout: Option<String>,
    /// The main daemon that asks.
    main: String,
}

/// The body of `POST /api/cloud-storage/main/result`.
#[derive(serde::Deserialize)]
pub(crate) struct ResultBody {
    /// The main daemon that sent.
    main: String,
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

/// `POST /api/cloud-storage/main {"daemon_id"}`: 200 with the holder when the claim is
/// taken or renewed; 409 with the holder while another main daemon holds it, or with the
/// reason when this daemon has its own connection; 400 for an id that is not another daemon.
pub(crate) async fn claim_route(m: MainSide, headers: HeaderMap, body: ClaimBody) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let main = body.daemon_id;
    if !main_id_is_valid(&main) || m.c.daemon_id.as_deref() == Some(main.as_str()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let own = {
        let m = m.clone();
        blocking_read(move || m.own_connection()).await
    };
    match own {
        Some(false) => {}
        Some(true) => {
            let reason = ClaimRefusal::OwnConnection;
            return (StatusCode::CONFLICT, Json(ClaimReply::Refused { reason })).into_response();
        }
        None => return stopped(),
    }
    let taken = match m.claim.lock() {
        Ok(mut claim) => claim.try_take(&main, SystemTime::now()),
        Err(e) => {
            tracing::warn!(error = %e, "the cloud claim is poisoned");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    match taken {
        Ok(()) => Json(ClaimReply::Held { held_by: main }).into_response(),
        Err(held_by) => (StatusCode::CONFLICT, Json(ClaimReply::Held { held_by })).into_response(),
    }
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
    let main = crate::main_claim::holder_at(&m.claim, SystemTime::now());
    let listed = blocking_read(move || {
        let own = m.own_connection();
        let list = vault::vault_list(&m.registry_path, &m.c.store, own, &host);
        list.map(|list| vault::VaultList { main, ..list })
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
/// that vault. 403 while the vault space is off or the vault is excluded; 409 to a main
/// daemon that does not hold the claim, while this daemon has its own connection, or for a
/// closed version 1 vault; 404 for no such vault.
pub(crate) async fn vault_route(m: MainSide, headers: HeaderMap, query: VaultQuery) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !m.holds(&query.main) {
        return StatusCode::CONFLICT.into_response();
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
/// send of this daemon is. 409 when the checkout's vault has another vault id, or to a main
/// daemon that does not hold the claim.
pub(crate) async fn result_route(m: MainSide, headers: HeaderMap, body: ResultBody) -> Response {
    if !m.is_from_a_daemon(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !m.holds(&body.main) {
        return StatusCode::CONFLICT.into_response();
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
mod claim_tests;
#[cfg(test)]
mod tests;
