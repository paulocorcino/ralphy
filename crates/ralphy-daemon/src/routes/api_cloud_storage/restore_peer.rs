//! A restore into a checkout of a peer with no connection of its own (ADR-0103 D12 and
//! ADR-0072 D8, amendments 2026-12-14): this daemon reads the version or the entry, and posts
//! it to the peer's write route with the relay grant it keeps for that checkout. The peer's
//! status is passed on. `GET /api/cloud-storage/targets` lists where a restore may go.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde::Serialize;

use super::main_restore::{MainEntryBody, MainInstallBody};
use super::main_side::NO_IDENTITY_HOST;
use super::restore::{
    copy_not_done, is_bearer, not_installed, InstallBody, InstallReply, RestoreEntryBody,
    RestoreEntryReply, RestorePaths,
};
use super::{failed, on_port, CloudShared};
use crate::peer::join::PeerJoin;
use crate::peer::{client, read_peer_store, PeerDescriptor};
use crate::routes::blocking_read;
use crate::vault::{self, Kept, PeerCheckout, VaultList, GRANT_HEADER};

const MAIN_INSTALL_PATH: &str = "/api/cloud-storage/main/install";
const MAIN_ENTRY_PATH: &str = "/api/cloud-storage/main/restore-entry";
pub(super) const VAULTS_PATH: &str = "/api/cloud-storage/main/vaults";

/// How long a peer has to take a write: a vault of about 36 MiB in base64, over loopback.
const PEER_WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// The peer `daemon_id` of this daemon's peers folder.
pub(super) async fn peer_named(peers: &PeerJoin, daemon_id: &str) -> Option<PeerDescriptor> {
    let (known, _) = read_peer_store(peers.peers_dir().to_path_buf()).await;
    known.into_iter().find(|p| p.daemon_id == daemon_id)
}

/// The relay grant this daemon keeps for the primary checkout of `repo` on `peer`.
async fn kept_grant(paths: &RestorePaths, peer: &str, repo: &str) -> Option<String> {
    let at = PeerCheckout {
        peer: peer.to_owned(),
        slug: repo.to_owned(),
        checkout: String::new(),
    };
    let store = paths.store.clone();
    let kept = blocking_read(move || Kept::in_store(&store).token(&at)).await;
    match kept {
        Some(Ok(grant)) => grant,
        Some(Err(e)) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the kept relay grants are unreadable"
            );
            None
        }
        None => None,
    }
}

/// Posts `body` to `path` on `peer` with `grant`, and passes the peer's answer on: its reply
/// read as `R`, or its status.
pub(super) async fn relay<R: Serialize + DeserializeOwned>(
    peer: &PeerDescriptor,
    path: &str,
    body: &impl Serialize,
    grant: Option<String>,
) -> Response {
    let body = match serde_json::to_value(body) {
        Ok(body) => body,
        Err(e) => {
            tracing::warn!(error = %e, "a write for a peer could not be written");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let headers: Vec<(&str, &str)> = grant.iter().map(|g| (GRANT_HEADER, g.as_str())).collect();
    let answer = client::post_json_with(peer, path, &body, PEER_WRITE_TIMEOUT, &headers).await;
    match answer {
        Ok((200, reply)) => match serde_json::from_slice::<R>(&reply) {
            Ok(reply) => Json(reply).into_response(),
            Err(e) => {
                tracing::warn!(error = %e, "the reply of a peer write could not be read");
                StatusCode::BAD_GATEWAY.into_response()
            }
        },
        Ok((status, _)) => StatusCode::from_u16(status)
            .unwrap_or(StatusCode::BAD_GATEWAY)
            .into_response(),
        Err(e) => {
            let why = client::transport_failed(peer, format!("{e:#}")).await;
            tracing::info!(peer = %peer.daemon_id, %why, "the peer did not take a write");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}

/// `POST /api/cloud-storage/install` for the peer `daemon_id`: this daemon reads the version
/// and posts its bytes to the peer.
pub(super) async fn install_on(
    c: &CloudShared,
    paths: &RestorePaths,
    daemon_id: &str,
    body: InstallBody,
) -> Response {
    let Some(peer) = peer_named(&c.peers, daemon_id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (copy, version) = (body.copy, body.version.clone());
    let read = on_port(c.storage.as_ref(), move |s| {
        Ok(vault::version_bytes(s, &copy, &version))
    })
    .await;
    let (created, bytes) = match read {
        None => return StatusCode::CONFLICT.into_response(),
        Some(Ok(Ok(read))) => read,
        Some(Ok(Err(e))) => return not_installed(&e),
        Some(Err(e)) => return failed(&e),
    };
    let grant = kept_grant(paths, daemon_id, &body.repo).await;
    let post = MainInstallBody {
        repo: body.repo,
        version: body.version,
        created: created.to_string(),
        bytes: data_encoding::BASE64.encode(&bytes),
    };
    relay::<InstallReply>(&peer, MAIN_INSTALL_PATH, &post, grant).await
}

/// `POST /api/cloud-storage/restore-entry` for the peer `daemon_id`: this daemon takes the
/// entry from its opened copy and posts its content to the peer.
pub(super) async fn restore_entry_on(
    c: &CloudShared,
    paths: &RestorePaths,
    daemon_id: &str,
    body: RestoreEntryBody,
) -> Response {
    let Some(peer) = peer_named(&c.peers, daemon_id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let at = (body.copy.as_str(), body.version.as_str());
    let entry = match paths.opened.entry_content(at, &body.entry, Instant::now()) {
        Ok(entry) => entry,
        Err(e) => return copy_not_done(&e),
    };
    let grant = kept_grant(paths, daemon_id, &body.repo).await;
    let post = MainEntryBody {
        repo: body.repo,
        entry: entry.path,
        content: data_encoding::BASE64.encode(&entry.content),
        overwrite: body.overwrite,
        executable: entry.executable,
    };
    relay::<RestoreEntryReply>(&peer, MAIN_ENTRY_PATH, &post, grant).await
}

/// A checkout a restore may write into: a project of this daemon (`daemon_id` null) or of a
/// peer with no connection of its own.
#[derive(serde::Serialize)]
struct Target {
    daemon_id: Option<String>,
    host: String,
    repo: String,
    label: String,
}

#[derive(serde::Serialize)]
struct TargetsReply {
    targets: Vec<Target>,
}

/// What `GET /api/cloud-storage/targets` reads.
#[derive(Clone)]
pub(crate) struct TargetsAt {
    pub(crate) c: CloudShared,
    pub(crate) registry_path: PathBuf,
    pub(crate) identity: crate::identity::LiveIdentity,
}

/// `GET /api/cloud-storage/targets`: the projects of this daemon, then those of each peer
/// whose vault list says it has no connection of its own.
pub(crate) async fn targets_route(t: TargetsAt, headers: HeaderMap) -> Response {
    if is_bearer(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let host = t
        .identity
        .current()
        .map_or_else(|| NO_IDENTITY_HOST.to_owned(), |i| i.name);
    let registry_path = t.registry_path.clone();
    let Some(mut targets) = blocking_read(move || local_targets(&registry_path, &host)).await
    else {
        tracing::warn!("the restore targets were not read");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    targets.extend(peer_targets(&t.c.peers).await);
    Json(TargetsReply { targets }).into_response()
}

fn local_targets(registry_path: &std::path::Path, host: &str) -> Vec<Target> {
    let repos = match crate::registry::load_from(registry_path) {
        Ok(repos) => repos,
        Err(e) => {
            tracing::warn!(error = format!("{e:#}"), "the registry was not read");
            return Vec::new();
        }
    };
    repos
        .repos
        .iter()
        .map(|(slug, entry)| Target {
            daemon_id: None,
            host: host.to_owned(),
            repo: slug.clone(),
            label: entry.project_name(slug),
        })
        .collect()
}

/// The projects of each peer that has no connection of its own, with the peer's host.
async fn peer_targets(peers: &PeerJoin) -> Vec<Target> {
    let served: Vec<(PeerDescriptor, String)> = peers
        .ask(VAULTS_PATH)
        .await
        .into_iter()
        .filter_map(|(peer, answer)| {
            let list = without_own_connection(&peer, answer.ok_body()?)?;
            Some((peer, list.host))
        })
        .collect();
    let each = served.iter().map(|(peer, host)| projects_of(peer, host));
    futures_util::future::join_all(each)
        .await
        .into_iter()
        .flatten()
        .collect()
}

/// The vault list `body` of `peer`, when it says the peer has no connection of its own.
fn without_own_connection(peer: &PeerDescriptor, body: &[u8]) -> Option<VaultList> {
    match serde_json::from_slice::<VaultList>(body) {
        Ok(list) => (!list.own_connection).then_some(list),
        Err(e) => {
            tracing::debug!(daemon_id = %peer.daemon_id, error = %e, "a vault list is unreadable");
            None
        }
    }
}

/// One row of a peer's `GET /api/repos`, as far as a target needs it.
#[derive(serde::Deserialize)]
struct PeerRepo {
    id: String,
    path: String,
    #[serde(default)]
    name: Option<String>,
}

/// The projects of `peer`, whose host is `host`. A peer that gives none is logged.
async fn projects_of(peer: &PeerDescriptor, host: &str) -> Vec<Target> {
    let rows = match client::get_repos(peer).await {
        Ok((200, body)) => {
            serde_json::from_slice::<Vec<PeerRepo>>(&body).map_err(|e| e.to_string())
        }
        Ok((status, _)) => Err(format!("status {status}")),
        Err(e) => Err(format!("{e:#}")),
    };
    let rows = match rows {
        Ok(rows) => rows,
        Err(why) => {
            tracing::debug!(daemon_id = %peer.daemon_id, %why, "the peer gave no project list");
            return Vec::new();
        }
    };
    rows.into_iter()
        .map(|row| Target {
            daemon_id: Some(peer.daemon_id.clone()),
            host: host.to_owned(),
            label: row
                .name
                .unwrap_or_else(|| crate::registry::project_name(&row.id, &row.path)),
            repo: row.id,
        })
        .collect()
}

#[cfg(test)]
mod tests;
