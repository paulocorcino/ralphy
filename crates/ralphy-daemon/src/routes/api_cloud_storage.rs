//! `GET /api/cloud-storage`, `POST /api/cloud-storage/connect` and
//! `POST /api/cloud-storage/disconnect`: the cloud storage connection of this
//! daemon (ADR-0103 D6) and the cloud state of each of its peers ([`peer_rows`]).
//! `POST /api/cloud-storage/space` turns the sends of the vaults after each change
//! on or off (D10), here or on a peer. `?local=1` is this daemon's own state. A
//! request that names the `daemon_id` of a peer runs on that peer ([`peer`]), so
//! the peer keeps its own token. `/api/cloud-storage/main/*`
//! are the calls of a main daemon on this daemon ([`main_side`]). Every call
//! of the port blocks, so it runs off the runtime.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ralphy_cloud_storage::{CloudStorage, Connection, StorageError};

use super::RouterShared;
use crate::peer::cloud_sender;
use crate::peer::join::PeerJoin;

/// The largest body the two `POST` routes read (ADR-0072 D11): one object
/// with a daemon id.
const BODY_MAX_BYTES: usize = 256;

/// How often the daemon calls `status`, which refreshes a token that is due:
/// the provider drops a token unused for months (ADR-0103 D7).
const STATUS_EVERY: Duration = Duration::from_hours(24);

/// The path of this daemon's own state.
pub(crate) const LOCAL_PATH: &str = "/api/cloud-storage?local=1";

/// The one storage provider a build can carry; its adapter is chosen by the
/// composition root.
const PROVIDER: &str = "google-drive";

#[derive(serde::Deserialize)]
pub(crate) struct CloudStorageQuery {
    pub(crate) local: Option<u32>,
}

/// The body of the two `POST` routes; no `daemon_id` is this daemon.
#[derive(serde::Deserialize)]
pub(crate) struct TargetBody {
    #[serde(default)]
    pub(crate) daemon_id: Option<String>,
}

/// A [`Connection`] as the routes answer it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub(crate) enum ConnectionReply {
    Disconnected,
    Waiting {
        user_code: String,
        verify_url: String,
        expires_at: String,
    },
    CodeExpired,
    Connected {
        account: String,
    },
}

impl From<Connection> for ConnectionReply {
    fn from(connection: Connection) -> Self {
        match connection {
            Connection::Disconnected => Self::Disconnected,
            Connection::Waiting {
                user_code,
                verify_url,
                expires_at,
            } => Self::Waiting {
                user_code,
                verify_url,
                expires_at: expires_at.to_string(),
            },
            Connection::CodeExpired => Self::CodeExpired,
            Connection::Connected { account } => Self::Connected { account },
        }
    }
}

/// This daemon's provider and connection, and whether its vaults are sent after each change.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct LocalReply {
    pub(crate) provider: Option<String>,
    pub(crate) connection: ConnectionReply,
    #[serde(default)]
    pub(crate) vault_space: bool,
}

/// The path of the vault space switch.
pub(crate) const SPACE_PATH: &str = "/api/cloud-storage/space";

/// The body of `POST /api/cloud-storage/space`; no `daemon_id` is this daemon.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SpaceBody {
    vaults: bool,
    #[serde(default)]
    daemon_id: Option<String>,
}

/// The reply of `POST /api/cloud-storage/space`: the switch as it is now.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct SpaceReply {
    pub(crate) vault_space: bool,
}

/// The joined reply of `GET /api/cloud-storage`.
#[derive(Debug, serde::Serialize)]
pub(crate) struct FleetReply {
    pub(crate) local: LocalReply,
    pub(crate) peers: Vec<peer_rows::PeerReply>,
}

/// What the routes read.
#[derive(Clone)]
pub(crate) struct CloudShared {
    pub(crate) storage: Option<Arc<dyn CloudStorage>>,
    pub(crate) peers: Arc<PeerJoin>,
    pub(crate) daemon_id: Option<String>,
    /// The daemon store, which keeps the switch of the vault space.
    pub(crate) store: PathBuf,
}

/// The verb a `POST` route runs on the port.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Change {
    Connect,
    Disconnect,
}

impl Change {
    pub(crate) fn path(self) -> &'static str {
        match self {
            Self::Connect => "/api/cloud-storage/connect",
            Self::Disconnect => "/api/cloud-storage/disconnect",
        }
    }

    fn run(self, storage: &dyn CloudStorage) -> Result<Connection, StorageError> {
        match self {
            Self::Connect => storage.connect(),
            Self::Disconnect => storage.disconnect().map(|()| Connection::Disconnected),
        }
    }
}

/// Runs `call` on the port off the runtime. `None`: the build has no provider.
async fn on_port<T: Send + 'static>(
    storage: Option<&Arc<dyn CloudStorage>>,
    call: impl FnOnce(&dyn CloudStorage) -> Result<T, StorageError> + Send + 'static,
) -> Option<Result<T, StorageError>> {
    let storage = Arc::clone(storage?);
    let ran = tokio::task::spawn_blocking(move || call(storage.as_ref())).await;
    Some(ran.unwrap_or_else(|e| Err(StorageError::Refused(format!("the call stopped: {e}")))))
}

/// This daemon's state. A failed `status` is shown as disconnected, and logged.
async fn local_state(c: &CloudShared) -> LocalReply {
    let connection = match on_port(c.storage.as_ref(), |s| s.status()).await {
        None => ConnectionReply::Disconnected,
        Some(Ok(connection)) => connection.into(),
        Some(Err(e)) => {
            tracing::warn!(error = %e, "the cloud storage state could not be read");
            ConnectionReply::Disconnected
        }
    };
    let store = c.store.clone();
    let vault_space = tokio::task::spawn_blocking(move || crate::vault::vault_space(&store))
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the vault space switch could not be read");
            false
        });
    LocalReply {
        provider: c.storage.as_ref().map(|_| PROVIDER.to_owned()),
        connection,
        vault_space,
    }
}

/// `POST /api/cloud-storage/space {"vaults": bool, "daemon_id"?}`: any other body is 400 and
/// changes nothing. Turning it on sends nothing at once: the next change of a vault does.
pub(crate) async fn space_route(c: CloudShared, body: axum::body::Bytes) -> Response {
    let Ok(SpaceBody { vaults, daemon_id }) = serde_json::from_slice(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match daemon_id {
        Some(id) if c.daemon_id.as_deref() != Some(id.as_str()) => {
            peer_rows::space_on(&c.peers, &id, vaults).await
        }
        Some(_) | None => space_here(&c, vaults).await,
    }
}

/// Writes the vault space switch of this daemon.
async fn space_here(c: &CloudShared, vaults: bool) -> Response {
    let store = c.store.clone();
    let set = tokio::task::spawn_blocking(move || crate::vault::set_vault_space(&store, vaults));
    match set.await {
        Ok(Ok(())) => Json(SpaceReply {
            vault_space: vaults,
        })
        .into_response(),
        Ok(Err(e)) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the vault space switch was not written"
            );
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "the vault space switch stopped");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `GET /api/cloud-storage[?local=1]`.
pub(crate) async fn state_route(c: CloudShared, local_only: bool) -> Response {
    let local = local_state(&c).await;
    if local_only {
        return Json(local).into_response();
    }
    let peers = peer_rows::peer_rows(&c).await;
    Json(FleetReply { local, peers }).into_response()
}

/// The reply to a failed call of the port: the status only, as the page words it.
fn failed(e: &StorageError) -> Response {
    tracing::warn!(error = %e, "a cloud storage call failed");
    StatusCode::BAD_GATEWAY.into_response()
}

/// `POST /api/cloud-storage/<change>` on this daemon.
async fn change_here(c: &CloudShared, change: Change) -> Response {
    match on_port(c.storage.as_ref(), move |s| change.run(s)).await {
        None => StatusCode::CONFLICT.into_response(),
        Some(Ok(connection)) => Json(ConnectionReply::from(connection)).into_response(),
        Some(Err(e)) => failed(&e),
    }
}

/// `POST /api/cloud-storage/<change> {"daemon_id"?}`: here, or on the peer named.
pub(crate) async fn change_route(c: CloudShared, change: Change, body: TargetBody) -> Response {
    match body.daemon_id {
        Some(id) if c.daemon_id.as_deref() != Some(id.as_str()) => {
            peer::change_on(&c.peers, &id, change).await
        }
        Some(_) | None => change_here(&c, change).await,
    }
}

/// Calls `status` on `storage` every `every` until `shutdown`, so a token that
/// is due is refreshed even while no page asks.
pub(crate) async fn status_every(
    storage: Arc<dyn CloudStorage>,
    every: Duration,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = ticks.tick() => {}
            _ = shutdown.changed() => return,
        }
        if let Some(Err(e)) = on_port(Some(&storage), |s| s.status()).await {
            tracing::info!(error = %e, "the daily cloud storage check failed");
        }
    }
}

/// The routes, behind the guard every route has, and the daily
/// `status` call, started with them when the build has a provider.
pub(crate) fn cloud_storage_routes(s: &RouterShared) -> Router {
    let c = CloudShared {
        storage: s.cloud_storage.clone(),
        peers: Arc::clone(&s.peer_join),
        daemon_id: s.daemon_id.clone(),
        store: s
            .registry_path
            .parent()
            .unwrap_or(&s.registry_path)
            .to_path_buf(),
    };
    if let (Some(storage), Ok(runtime)) = (&c.storage, tokio::runtime::Handle::try_current()) {
        runtime.spawn(status_every(
            Arc::clone(storage),
            STATUS_EVERY,
            s.shutdown.clone(),
        ));
        spawn_cloud_sender(s, storage, &runtime);
    }
    let read = {
        let c = c.clone();
        move |Query(query): Query<CloudStorageQuery>| state_route(c.clone(), query.local == Some(1))
    };
    let change = |change: Change| {
        let c = c.clone();
        post(move |Json(body): Json<TargetBody>| change_route(c.clone(), change, body))
            .layer(DefaultBodyLimit::max(BODY_MAX_BYTES))
    };
    let paths = restore::RestorePaths {
        registry_path: s.registry_path.clone(),
        store: super::ws_command::store_dir(&s.peers_dir),
        opened: crate::vault::OpenedCopies::default(),
    };
    let space = {
        let c = c.clone();
        post(move |body: axum::body::Bytes| space_route(c.clone(), body))
            .layer(DefaultBodyLimit::max(BODY_MAX_BYTES))
    };
    Router::new()
        .merge(vault_routes::main_side_routes(s, &c, &paths))
        .merge(vault_routes::restore_routes(s, &c, &paths))
        .route("/api/cloud-storage", get(read))
        .route("/api/cloud-storage/space", space)
        .route("/api/cloud-storage/connect", change(Change::Connect))
        .route("/api/cloud-storage/disconnect", change(Change::Disconnect))
}

/// Starts the sends of this daemon for its peers, when it has an identity to claim them with.
fn spawn_cloud_sender(
    s: &RouterShared,
    storage: &Arc<dyn CloudStorage>,
    runtime: &tokio::runtime::Handle,
) {
    let Some(daemon_id) = s.daemon_id.clone() else {
        return;
    };
    let sender = cloud_sender::CloudSender {
        storage: Arc::clone(storage),
        peers_dir: s.peers_dir.clone(),
        daemon_id,
        pollers: Arc::clone(&s.peer_pollers),
        timing: cloud_sender::Timing::DAEMON,
        now: s.cloud_now.clone(),
    };
    runtime.spawn(cloud_sender::run(sender, s.shutdown.clone()));
}

mod main_restore;
mod main_side;
mod peer;
mod peer_rows;
mod restore;
mod restore_peer;
mod vault_routes;

#[cfg(test)]
mod tests;
