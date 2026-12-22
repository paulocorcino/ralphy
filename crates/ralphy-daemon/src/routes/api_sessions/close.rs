//! `POST /api/sessions/close`: end a console here, or ask its peer to.

use std::sync::Arc;

use axum::extract::Query;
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
    let path = super::on_peer::session_path("close", peer, id, slug);
    let answer = peer::client::post_json(peer, &path, &serde_json::json!({})).await;
    super::on_peer::relayed(peer, answer).await
}
