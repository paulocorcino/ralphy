//! `POST /api/sessions/close`: end a console here, or ask its peer to.

use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{CloseQuery, PEER_SESSIONS};
use crate::peer::join::PeerJoin;
use crate::{identity, peer, session};

/// `POST /api/sessions/close?id=<id>[&repo=<repo-ref>]`: end a local session or
/// route a peer-owned numeric id using its composite repo ref.
pub(crate) async fn close_session_route(
    Query(q): Query<CloseQuery>,
    sessions: Arc<session::SessionManager>,
    peers: Arc<PeerJoin>,
    identity: Option<identity::Identity>,
) -> Response {
    let local = identity
        .as_ref()
        .map_or_default(|identity| identity.id.to_string());
    match crate::routes::session_target::resolve(
        (q.id, q.daemon.as_deref(), q.repo.as_deref()),
        &sessions,
        &local,
        peers.peers_dir().to_path_buf(),
    )
    .await
    {
        Ok(crate::routes::session_target::Target::Local(_)) => close_local(&sessions, Some(q.id)),
        Ok(crate::routes::session_target::Target::Peer(peer, repo)) => {
            let closed = close_on_peer(&peer, q.id, repo.as_deref()).await;
            peers.forget(&peer.daemon_id, PEER_SESSIONS);
            closed
        }
        Err(refused) => refused.into_response(),
    }
}

fn close_local(sessions: &session::SessionManager, id: Option<u64>) -> Response {
    if id.is_some_and(|id| sessions.close(id)) {
        Json(serde_json::json!({ "closed": true })).into_response()
    } else {
        crate::routes::session_target::unknown_session().into_response()
    }
}

/// Ask the peer that owns a session to close it, and answer with its reply.
async fn close_on_peer(peer: &peer::PeerDescriptor, id: u64, slug: Option<&str>) -> Response {
    let daemon = &peer.daemon_id;
    let mut path = format!("/api/sessions/close?id={id}&daemon={daemon}");
    if let Some(slug) = slug {
        let repo = crate::routes::encode_query_value(&format!("{daemon}/{slug}"));
        path.push_str("&repo=");
        path.push_str(&repo);
    }
    match peer::client::post_json(peer, &path, &serde_json::json!({})).await {
        Ok((200, body)) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            body,
        )
            .into_response(),
        Ok((404, _)) => (StatusCode::NOT_FOUND, "unknown session").into_response(),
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
