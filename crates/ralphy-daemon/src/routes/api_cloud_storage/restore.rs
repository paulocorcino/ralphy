//! `GET /api/cloud-storage/copies` and `POST /api/cloud-storage/install`: the cloud copies of
//! the account, and a version of one written into a registered checkout (ADR-0103 D12). Both
//! need the operator session, as the vault's writes do: a bearer is refused (ADR-0092 D10).

use std::path::PathBuf;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{failed, on_port, CloudShared};
use crate::audit::Actor;
use crate::routes::audit_layer::actor_of;
use crate::vault::{self, InstallError};

/// The largest body `POST /api/cloud-storage/install` reads (ADR-0072 D11): a copy id, a
/// version name and a project name.
pub(super) const INSTALL_BODY_MAX_BYTES: usize = 1024;

/// The body of `POST /api/cloud-storage/install`.
#[derive(serde::Deserialize)]
pub(crate) struct InstallBody {
    copy: String,
    version: String,
    repo: String,
}

#[derive(serde::Serialize)]
struct CopiesReply {
    copies: Vec<vault::CloudCopy>,
}

#[derive(serde::Serialize)]
struct InstallReply {
    installed: String,
    backup: Option<String>,
}

/// Where the restore routes read and write.
#[derive(Clone)]
pub(crate) struct RestorePaths {
    pub(crate) registry_path: PathBuf,
    pub(crate) store: PathBuf,
}

fn is_bearer(headers: &HeaderMap) -> bool {
    actor_of(headers, None) == Actor::Bearer
}

/// `GET /api/cloud-storage/copies`.
pub(crate) async fn copies_route(c: CloudShared, headers: HeaderMap) -> Response {
    if is_bearer(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match on_port(c.storage.as_ref(), |s| vault::list_copies(s)).await {
        None => StatusCode::CONFLICT.into_response(),
        Some(Ok(copies)) => Json(CopiesReply { copies }).into_response(),
        Some(Err(e)) => failed(&e),
    }
}

/// `POST /api/cloud-storage/install {"copy", "version", "repo"}`.
pub(crate) async fn install_route(
    c: CloudShared,
    paths: RestorePaths,
    headers: HeaderMap,
    body: InstallBody,
) -> Response {
    if is_bearer(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let installed = on_port(c.storage.as_ref(), move |s| {
        let target = (body.copy.as_str(), body.version.as_str());
        let now = jiff::Timestamp::now();
        let at = (paths.registry_path.as_path(), paths.store.as_path());
        Ok(vault::install_into(s, at, &body.repo, target, now))
    })
    .await;
    match installed {
        None => StatusCode::CONFLICT.into_response(),
        Some(Ok(Ok(done))) => Json(InstallReply {
            installed: done.installed.display().to_string(),
            backup: done.backup.map(|b| b.display().to_string()),
        })
        .into_response(),
        Some(Ok(Err(e))) => not_installed(&e),
        Some(Err(e)) => failed(&e),
    }
}

/// The status of an install that wrote nothing; the page words it.
fn not_installed(e: &InstallError) -> Response {
    let status = match e {
        InstallError::UnknownRepo | InstallError::NoSuchVersion => StatusCode::NOT_FOUND,
        InstallError::BadName => StatusCode::BAD_REQUEST,
        InstallError::NotAVault => StatusCode::UNPROCESSABLE_ENTITY,
        InstallError::Storage(e) => return failed(e),
        InstallError::Disk(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    tracing::warn!(error = %e, "a cloud copy was not installed");
    status.into_response()
}
