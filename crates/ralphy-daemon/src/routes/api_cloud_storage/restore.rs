//! `GET /api/cloud-storage/copies` and `POST /api/cloud-storage/install`: the cloud copies of
//! the account, and a version of one written into a registered checkout (ADR-0103 D12).
//! `open`, `restore-entry` and `delete`: a version opened in memory, one entry of it written
//! into a checkout, and a copy deleted (D12, D13). Every route needs the operator session, as
//! the vault's writes do: a bearer is refused (ADR-0092 D10).

use std::path::PathBuf;
use std::time::Instant;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{failed, on_port, CloudShared};
use crate::audit::Actor;
use crate::routes::audit_layer::actor_of;
use crate::vault::{self, CopyError, EntryRestored, InstallError, OpenedCopies};

/// The largest body `POST /api/cloud-storage/install` reads (ADR-0072 D11): a copy id, a
/// version name and a project name.
pub(super) const INSTALL_BODY_MAX_BYTES: usize = 1024;

/// The body of `POST /api/cloud-storage/install`; no `daemon_id` is this daemon.
#[derive(serde::Deserialize)]
pub(crate) struct InstallBody {
    pub(super) copy: String,
    pub(super) version: String,
    pub(super) repo: String,
    #[serde(default)]
    pub(super) daemon_id: Option<String>,
}

#[derive(serde::Serialize)]
struct CopiesReply {
    copies: Vec<vault::CloudCopy>,
}

/// What an install wrote, here or on a peer.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct InstallReply {
    pub(super) installed: String,
    pub(super) backup: Option<String>,
}

impl InstallReply {
    pub(super) fn of(done: vault::Installed) -> InstallReply {
        InstallReply {
            installed: done.installed.display().to_string(),
            backup: done.backup.map(|b| b.display().to_string()),
        }
    }
}

/// The largest body of `open`, `restore-entry` and `delete` (ADR-0072 D11): names, a
/// password and an entry path.
pub(super) const COPY_BODY_MAX_BYTES: usize = 8 * 1024;

/// The body of `POST /api/cloud-storage/open`.
#[derive(serde::Deserialize)]
pub(crate) struct OpenBody {
    copy: String,
    version: String,
    password: String,
}

/// The body of `POST /api/cloud-storage/restore-entry`; no `daemon_id` is this daemon.
#[derive(serde::Deserialize)]
pub(crate) struct RestoreEntryBody {
    pub(super) copy: String,
    pub(super) version: String,
    pub(super) entry: String,
    pub(super) repo: String,
    #[serde(default)]
    pub(super) overwrite: bool,
    #[serde(default)]
    pub(super) daemon_id: Option<String>,
}

/// The body of `POST /api/cloud-storage/delete`.
#[derive(serde::Deserialize)]
pub(crate) struct DeleteBody {
    copy: String,
}

#[derive(serde::Serialize)]
struct OpenReply {
    entries: Vec<vault::OpenedEntry>,
}

/// What a restore of one entry did, here or on a peer.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct RestoreEntryReply {
    pub(super) restored: bool,
    pub(super) ask: Option<Ask>,
    pub(super) target: String,
}

impl RestoreEntryReply {
    pub(super) fn of(restored: EntryRestored, target: String) -> RestoreEntryReply {
        let (restored, ask) = match restored {
            EntryRestored::Written => (true, None),
            EntryRestored::AskOverwrite => (false, Some(Ask::Overwrite)),
        };
        RestoreEntryReply {
            restored,
            ask,
            target,
        }
    }
}

/// What a restore of an entry waits for the operator to confirm.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Ask {
    Overwrite,
}

#[derive(serde::Serialize)]
struct DeleteReply {
    deleted: usize,
}

/// Where the restore routes read and write, and the copies opened in memory.
#[derive(Clone)]
pub(crate) struct RestorePaths {
    pub(crate) registry_path: PathBuf,
    pub(crate) store: PathBuf,
    pub(crate) opened: OpenedCopies,
}

pub(super) fn is_bearer(headers: &HeaderMap) -> bool {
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
    if let Some(peer) = on_a_peer(&c, body.daemon_id.as_deref()) {
        return super::restore_peer::install_on(&c, &paths, &peer, body).await;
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
        Some(Ok(Ok(done))) => Json(InstallReply::of(done)).into_response(),
        Some(Ok(Err(e))) => not_installed(&e),
        Some(Err(e)) => failed(&e),
    }
}

/// The peer `daemon_id` names, or `None` for this daemon.
fn on_a_peer(c: &CloudShared, daemon_id: Option<&str>) -> Option<String> {
    daemon_id
        .filter(|id| c.daemon_id.as_deref() != Some(*id))
        .map(str::to_owned)
}

/// The status of an install that wrote nothing; the page words it.
pub(super) fn not_installed(e: &InstallError) -> Response {
    let status = match e {
        InstallError::UnknownRepo | InstallError::NoSuchVersion => StatusCode::NOT_FOUND,
        InstallError::BadName => StatusCode::BAD_REQUEST,
        InstallError::NotAVault => StatusCode::UNPROCESSABLE_ENTITY,
        InstallError::VaultThere => StatusCode::PRECONDITION_FAILED,
        InstallError::Storage(e) => return failed(e),
        InstallError::Disk(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    tracing::warn!(error = %e, "a cloud copy was not installed");
    status.into_response()
}

/// Refuses a bearer (403), and a request that may have crossed a network in clear text
/// (426): the password and the content of an entry are secrets.
fn refused_for_a_secret(headers: &HeaderMap) -> Option<Response> {
    if is_bearer(headers) {
        return Some(StatusCode::FORBIDDEN.into_response());
    }
    if !crate::routes::request_may_carry_a_secret(headers) {
        return Some(StatusCode::UPGRADE_REQUIRED.into_response());
    }
    None
}

/// `POST /api/cloud-storage/open {"copy", "version", "password"}`.
pub(crate) async fn open_route(
    c: CloudShared,
    paths: RestorePaths,
    headers: HeaderMap,
    body: OpenBody,
) -> Response {
    if let Some(refused) = refused_for_a_secret(&headers) {
        return refused;
    }
    let opened = on_port(c.storage.as_ref(), move |s| {
        let at = (body.copy.as_str(), body.version.as_str());
        Ok(paths.opened.open(s, at, &body.password, Instant::now()))
    })
    .await;
    match opened {
        None => StatusCode::CONFLICT.into_response(),
        Some(Ok(Ok(entries))) => Json(OpenReply { entries }).into_response(),
        Some(Ok(Err(e))) => copy_not_done(&e),
        Some(Err(e)) => failed(&e),
    }
}

/// `POST /api/cloud-storage/restore-entry {"copy", "version", "entry", "repo", "overwrite"?,
/// "daemon_id"?}`.
pub(crate) async fn restore_entry_route(
    c: CloudShared,
    paths: RestorePaths,
    headers: HeaderMap,
    body: RestoreEntryBody,
) -> Response {
    if let Some(refused) = refused_for_a_secret(&headers) {
        return refused;
    }
    if let Some(peer) = on_a_peer(&c, body.daemon_id.as_deref()) {
        return super::restore_peer::restore_entry_on(&c, &paths, &peer, body).await;
    }
    let target = body.entry.clone();
    let restored = crate::routes::blocking_read(move || {
        let checkout = vault::checkout_of(&paths.registry_path, &body.repo)?;
        let at = (body.copy.as_str(), body.version.as_str());
        let now = Instant::now();
        let opened = &paths.opened;
        opened.restore_entry(&checkout, at, (&body.entry, body.overwrite), now)
    })
    .await;
    match restored {
        Some(Ok(done)) => Json(RestoreEntryReply::of(done, target)).into_response(),
        Some(Err(e)) => copy_not_done(&e),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// `POST /api/cloud-storage/delete {"copy"}`.
pub(crate) async fn delete_route(
    c: CloudShared,
    paths: RestorePaths,
    headers: HeaderMap,
    body: DeleteBody,
) -> Response {
    if is_bearer(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let deleted = on_port(c.storage.as_ref(), move |s| {
        paths.opened.forget_copy(&body.copy);
        Ok(vault::delete_copy(s, &body.copy))
    })
    .await;
    match deleted {
        None => StatusCode::CONFLICT.into_response(),
        Some(Ok(Ok(deleted))) => {
            tracing::info!(objects = deleted, "a cloud copy was deleted");
            Json(DeleteReply { deleted }).into_response()
        }
        Some(Ok(Err(e))) => copy_not_done(&e),
        Some(Err(e)) => failed(&e),
    }
}

/// The status of an open, a restore of an entry or a delete that did nothing; the page words
/// it.
pub(super) fn copy_not_done(e: &CopyError) -> Response {
    let status = match e {
        CopyError::BadName | CopyError::BadTarget => StatusCode::BAD_REQUEST,
        CopyError::NotFound | CopyError::NotOpen | CopyError::UnknownRepo => StatusCode::NOT_FOUND,
        CopyError::NotAVault => StatusCode::UNPROCESSABLE_ENTITY,
        CopyError::WrongPassword => StatusCode::UNAUTHORIZED,
        CopyError::Storage(e) => return failed(e),
        CopyError::Disk(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    tracing::warn!(error = %e, "a cloud copy call did nothing");
    status.into_response()
}
