//! `GET /api/attention`: the attention list of this daemon and of its peers
//! (docs/adr/0085 D10). Each daemon serves its own list on `?local=1`; the
//! daemon the page talks to joins the peers' lists, as `/api/sessions` does.
//! The runs in the local list are the ones the attention tick read last
//! (`attention::tick`), which this module starts with the route.
//!
//! `POST /api/attention/dismiss` hides a request that may be hidden (D12),
//! on the daemon that owns it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::{DefaultBodyLimit, Query};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use super::api_idle::idle_routes;
use super::RouterShared;
use crate::attention::dismissals::Dismissals;
use crate::attention::done::DeskFiles;
use crate::attention::telegram::Notifier;
use crate::attention::tick::{self, Dismissed, Runs};
use crate::attention::{from_peer, AttentionList, AttentionRequest, PeerReader, RunsRead};
use crate::auto_sleep::Look;
use crate::peer::join::{name_unanswered, read_peer_lists, PeerJoin, PeerList, PEER_ATTENTION};
use crate::peer::read_peer_store;
use crate::{fleet, peer, presence_board, session};

#[derive(serde::Deserialize)]
pub(crate) struct AttentionQuery {
    pub(crate) local: Option<u32>,
}

/// The runs of the last tick. A poisoned lock is logged and reads as none.
fn last_runs(runs: &Runs) -> RunsRead {
    match runs.lock() {
        Ok(runs) => runs.clone(),
        Err(e) => {
            tracing::warn!(error = %e, "the attention runs are poisoned");
            RunsRead::default()
        }
    }
}

/// This daemon's own list: its consoles now, the runs of the last tick, and
/// no dismissed request.
fn local_list(
    sessions: &session::SessionManager,
    runs: &Runs,
    dismissed: &Dismissed,
) -> Vec<AttentionRequest> {
    tick::list_with(sessions, &last_runs(runs), dismissed)
}

/// `GET /api/attention[?local=1]`.
pub(crate) async fn attention_route(
    sessions: Arc<session::SessionManager>,
    (runs, dismissed): (Runs, Dismissed),
    (peers, presence, telegram): (Arc<PeerJoin>, presence_board::Shared, PathBuf),
    local_only: bool,
) -> Response {
    let mut requests = local_list(&sessions, &runs, &dismissed);
    if local_only {
        let present = presence_board::present_now(&presence);
        let own_bot = super::blocking_read(move || {
            matches!(crate::telegram_state::bot_at(&telegram), Ok(Some(_)))
        })
        .await;
        return Json(AttentionList {
            requests,
            present: Some(present),
            own_bot,
        })
        .into_response();
    }
    // A peer that did not answer is named, never read as "nothing waits
    // there".
    let (lists, unanswered) = read_peer_lists(&peers).await;
    for PeerList { daemon_id, list } in lists {
        requests.extend(
            list.requests
                .into_iter()
                .filter_map(|request| from_peer(&daemon_id, request, PeerReader::Page)),
        );
    }
    let mut response = Json(AttentionList {
        requests,
        present: None,
        own_bot: None,
    })
    .into_response();
    name_unanswered(&mut response, &unanswered);
    response
}

/// The largest dismiss body the route reads (ADR-0072 D11). The body is one
/// object with a request id: a daemon id (26 characters), a `/`, and a
/// short local id.
const DISMISS_MAX_BYTES: usize = 1024;

/// The body of `POST /api/attention/dismiss`.
#[derive(serde::Deserialize)]
pub(crate) struct DismissBody {
    pub(crate) id: String,
}

/// The text of a refusal to hide a live request.
const STILL_OPEN: &str = "the request is still open and cannot be hidden";

/// The owner of a request id: `Some((daemon_id, id on that daemon))` for a
/// peer's request. A local id (`console:`, `run:`, `issue:`) has no `/`.
fn peer_of(id: &str) -> Option<(&str, &str)> {
    id.split_once('/')
}

/// `POST /api/attention/dismiss {"id"}`: 200 for a request that may be
/// hidden, or one already hidden; 409 for a live request; 404 for an id
/// that names no request. A peer's request is dismissed on its peer.
pub(crate) async fn dismiss_route(
    sessions: Arc<session::SessionManager>,
    (runs, dismissed): (Runs, Dismissed),
    peers: Arc<PeerJoin>,
    body: DismissBody,
) -> Response {
    match peer_of(&body.id) {
        Some((daemon_id, id)) => {
            let dismissed = dismiss_on_peer(peers.peers_dir().to_path_buf(), daemon_id, id).await;
            peers.forget(daemon_id, PEER_ATTENTION);
            dismissed
        }
        None => dismiss_local(&sessions, &runs, &dismissed, &body.id),
    }
}

fn dismiss_local(
    sessions: &session::SessionManager,
    runs: &Runs,
    dismissed: &Dismissed,
    id: &str,
) -> Response {
    let runs = last_runs(runs);
    let consoles = sessions.list_at(std::time::SystemTime::now());
    let mut dismissed = match dismissed.lock() {
        Ok(dismissed) => dismissed,
        Err(e) => {
            tracing::warn!(error = %e, "the attention dismissals are poisoned");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "the dismissals cannot be read",
            )
                .into_response();
        }
    };
    // An id already dismissed is dismissed again, which stores nothing: its
    // request may have ended since, and the answer is still 200.
    let request = crate::attention::list(&consoles, &runs, &|_| false)
        .into_iter()
        .find(|request| request.id == id);
    match request {
        Some(request) if !request.dismissable => (StatusCode::CONFLICT, STILL_OPEN).into_response(),
        None if !dismissed.contains(id) => {
            (StatusCode::NOT_FOUND, "unknown request").into_response()
        }
        _ => match dismissed.dismiss(id) {
            Ok(_) => Json(serde_json::json!({ "dismissed": true })).into_response(),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "could not store a dismissal");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "the dismissal could not be stored",
                )
                    .into_response()
            }
        },
    }
}

/// Dismiss `id` on the peer `daemon_id`, and answer with its answer.
async fn dismiss_on_peer(peers_dir: PathBuf, daemon_id: &str, id: &str) -> Response {
    let (peers, rejects) = read_peer_store(peers_dir).await;
    let Some(peer) = peers.iter().find(|peer| peer.daemon_id == daemon_id) else {
        return (
            StatusCode::BAD_GATEWAY,
            fleet::unknown_daemon(daemon_id, &rejects),
        )
            .into_response();
    };
    let body = serde_json::json!({ "id": id });
    match peer::client::post_json(peer, "/api/attention/dismiss", &body).await {
        Ok((200, body)) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            body,
        )
            .into_response(),
        Ok((404, _)) => (StatusCode::NOT_FOUND, "unknown request").into_response(),
        Ok((409, _)) => (StatusCode::CONFLICT, STILL_OPEN).into_response(),
        Ok((status, body)) => (
            StatusCode::BAD_GATEWAY,
            format!(
                "peer {} answered HTTP {status}: {}",
                peer.environment,
                String::from_utf8_lossy(&body)
            ),
        )
            .into_response(),
        Err(error) => (
            StatusCode::BAD_GATEWAY,
            peer::client::transport_failed(peer, format!("{error:#}")).await,
        )
            .into_response(),
    }
}

/// What a pass of the idle-time trigger reads of the desk and the attention
/// list. A desk that cannot be read gives none: no console is then ended.
fn idle_look(
    sessions: Arc<session::SessionManager>,
    desk: PathBuf,
    (runs, dismissed): (Runs, Dismissed),
) -> impl Fn() -> futures_util::future::BoxFuture<'static, Option<Look>> + Clone {
    move || {
        let requests = local_list(&sessions, &runs, &dismissed);
        let desk = desk.clone();
        Box::pin(async move {
            let read = move || crate::routes::read_always_on(&desk);
            let always_on = match crate::routes::blocking_read(read).await? {
                Ok(records) => records,
                Err(e) => {
                    tracing::warn!(error = %format!("{e:#}"), "idle consoles: desk unreadable");
                    return None;
                }
            };
            let console = |r: AttentionRequest| r.console?.parse().ok();
            let open_requests = requests.into_iter().filter_map(console).collect();
            Some(Look {
                always_on,
                open_requests,
            })
        })
    }
}

/// `/api/attention` and `/api/attention/dismiss`, behind the same guard as
/// `/api/sessions`, and the attention tick that reads the runs for them. The
/// tick is started here, as the store watch is started where the router is
/// built: it needs the router's sessions and push bus, and a router built
/// with no runtime starts no tick. The dismissals are read once, from the
/// store of the repo registry.
pub(crate) fn attention_routes(s: &RouterShared) -> Router {
    let sessions = Arc::clone(&s.sessions);
    let peers = Arc::clone(&s.peer_join);
    let presence = Arc::clone(&s.presence);
    let telegram_config = s.stores.telegram_config.clone();
    let runs = Runs::default();
    let dismissed: Dismissed = Arc::new(Mutex::new(Dismissals::in_store_of(&s.registry_path)));
    let look = idle_look(
        Arc::clone(&sessions),
        s.desk_path.clone(),
        (Arc::clone(&runs), Arc::clone(&dismissed)),
    );
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        let files = DeskFiles {
            desk: s.desk_path.clone(),
            registry: s.registry_path.clone(),
        };
        let telegram = Notifier::new(
            s.stores.telegram_config.clone(),
            (Arc::clone(&s.presence), Arc::clone(&s.telegram_claim)),
            Arc::clone(&peers),
            s.daemon_id.clone(),
        );
        runtime.spawn(tick::run(
            files,
            Arc::clone(&sessions),
            (Arc::clone(&runs), Arc::clone(&dismissed)),
            (s.pushes.clone(), telegram),
            (s.shutdown.clone(), s.attention_every),
        ));
        let shutdown = s.shutdown.clone();
        runtime.spawn(crate::auto_sleep::run(
            Arc::clone(&sessions),
            look.clone(),
            shutdown,
        ));
    }
    let idle = idle_routes(Arc::clone(&sessions), s.desk_path.clone(), look);
    let read = {
        let (sessions, runs, dismissed, join) = (
            Arc::clone(&sessions),
            Arc::clone(&runs),
            Arc::clone(&dismissed),
            Arc::clone(&peers),
        );
        move |Query(query): Query<AttentionQuery>| {
            attention_route(
                Arc::clone(&sessions),
                (Arc::clone(&runs), Arc::clone(&dismissed)),
                (
                    Arc::clone(&join),
                    Arc::clone(&presence),
                    telegram_config.clone(),
                ),
                query.local == Some(1),
            )
        }
    };
    let dismiss = move |Json(body): Json<DismissBody>| {
        dismiss_route(
            Arc::clone(&sessions),
            (Arc::clone(&runs), Arc::clone(&dismissed)),
            Arc::clone(&peers),
            body,
        )
    };
    Router::new()
        .route("/api/attention", get(read))
        .route(
            "/api/attention/dismiss",
            post(dismiss).layer(DefaultBodyLimit::max(DISMISS_MAX_BYTES)),
        )
        .merge(idle)
}

#[cfg(test)]
mod tests;
