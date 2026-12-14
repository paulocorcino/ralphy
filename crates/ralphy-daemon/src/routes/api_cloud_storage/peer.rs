//! A connect or disconnect for a peer: the daemon the page talks to sends it
//! to that peer's own daemon, which runs the flow and keeps its own token
//! (ADR-0103 D6), and passes the peer's connection on.

use std::time::Duration;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{Change, ConnectionReply, LOCAL_PATH};
use crate::peer::join::PeerJoin;
use crate::peer::{client, read_peer_store};

/// How long the peer may take: its own call to the provider has a 30 s limit.
const PEER_CHANGE_TIMEOUT: Duration = Duration::from_secs(40);

/// Runs `change` on the peer `daemon_id`.
pub(super) async fn change_on(peers: &PeerJoin, daemon_id: &str, change: Change) -> Response {
    let (known, _) = read_peer_store(peers.peers_dir().to_path_buf()).await;
    let Some(peer) = known.into_iter().find(|p| p.daemon_id == daemon_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = serde_json::json!({});
    let answer = client::post_json_timeout(&peer, change.path(), &body, PEER_CHANGE_TIMEOUT).await;
    peers.forget(daemon_id, LOCAL_PATH);
    match answer {
        Ok((200, body)) => passed_on(&body),
        Ok((status, _)) => StatusCode::from_u16(status)
            .unwrap_or(StatusCode::BAD_GATEWAY)
            .into_response(),
        Err(e) => {
            let why = client::transport_failed(&peer, format!("{e:#}")).await;
            tracing::info!(peer = %peer.daemon_id, %why, "the peer did not answer");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}

/// `body` read into this daemon's own reply, so only its fields go on.
fn passed_on(body: &[u8]) -> Response {
    match serde_json::from_slice::<ConnectionReply>(body) {
        Ok(reply) => Json(reply).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "the cloud storage reply of the peer could not be read");
            StatusCode::BAD_GATEWAY.into_response()
        }
    }
}
