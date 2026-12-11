//! The plan quota of a project of a peer daemon: the daemon the page talks to
//! asks `GET /api/quota?local=1` of the one peer that holds the project and
//! passes its reply on (ADR-0098 D1, D6). A peer that does not answer within
//! the peer timeout, or has no such route, gives no reading (D7). The request
//! is the one route an older peer may lack, so it needs no new peer protocol
//! version.

use std::path::Path;

use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{QuotaQuery, QuotaReply, QuotaShared};
use crate::fleet::{self, Route};
use crate::peer::{self, client, PeerDescriptor};

/// The peer that holds the project of `query`, when it is a project of a
/// known peer and the plan quota of this daemon is on.
pub(super) async fn holder(
    q: &QuotaShared,
    peers_dir: &Path,
    query: &QuotaQuery,
) -> Option<PeerDescriptor> {
    if query.local == Some(1) || !q.state.enabled() {
        return None;
    }
    let repo = query.repo.as_deref()?;
    let daemon_id = q.daemon_id.as_deref().unwrap_or_default();
    if !matches!(
        fleet::route(repo, daemon_id, &[]),
        Route::UnknownDaemon { .. }
    ) {
        return None;
    }
    let (peers, _) = peer::read_peer_store(peers_dir.to_path_buf()).await;
    match fleet::route(repo, daemon_id, &peers) {
        Route::Peer { peer, .. } => Some(peer.clone()),
        Route::Local { .. } | Route::UnknownDaemon { .. } => None,
    }
}

/// The reply of `peer` to `GET /api/quota?local=1`, or no reading.
pub(super) async fn ask(peer: &PeerDescriptor) -> Response {
    match client::get(peer, "/api/quota?local=1").await {
        Ok((200, body)) => passed_on(peer, &body),
        Ok((status, _)) => {
            tracing::info!(peer = %peer.daemon_id, status, "the peer has no quota route");
            no_reading()
        }
        Err(e) => {
            let why = client::transport_failed(peer, format!("{e:#}")).await;
            tracing::info!(peer = %peer.daemon_id, %why, "the peer did not answer the quota");
            no_reading()
        }
    }
}

/// `body` as it came, when it has the shape of a quota reply.
fn passed_on(peer: &PeerDescriptor, body: &[u8]) -> Response {
    let reply = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .filter(|v| v["enabled"].is_boolean() && v["agents"].is_array());
    if let Some(reply) = reply {
        return Json(reply).into_response();
    }
    tracing::warn!(peer = %peer.daemon_id, "the quota reply of the peer could not be read");
    no_reading()
}

fn no_reading() -> Response {
    Json(QuotaReply::none()).into_response()
}
