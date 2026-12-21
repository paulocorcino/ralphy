//! A session verb sent to the peer that owns the session, and its reply.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::peer;

/// The path of the session verb `verb` for the session `id` on `peer`; `slug`
/// is the repo the session runs in there.
pub(super) fn session_path(
    verb: &str,
    peer: &peer::PeerDescriptor,
    id: u64,
    slug: Option<&str>,
) -> String {
    let daemon = &peer.daemon_id;
    let mut path = format!("/api/sessions/{verb}?id={id}&daemon={daemon}");
    if let Some(slug) = slug {
        let repo = crate::routes::encode_query_value(&format!("{daemon}/{slug}"));
        path.push_str("&repo=");
        path.push_str(&repo);
    }
    path
}

/// What the peer `daemon` answers for the desk record `record` on
/// `/api/sessions/<what>`; `None` when it has nothing, is not known, is
/// older, or does not answer.
pub(super) async fn read_of_record(
    peers_dir: std::path::PathBuf,
    daemon: &str,
    what: &str,
    record: &str,
) -> Option<Vec<u8>> {
    let (peers, _) = peer::read_peer_store(peers_dir).await;
    let peer = peers.iter().find(|p| p.daemon_id == daemon)?;
    let record = crate::routes::encode_query_value(record);
    let path = format!("/api/sessions/{what}?record={record}");
    match peer::client::get(peer, &path).await {
        Ok((200, body)) => Some(body),
        Ok(_) => None,
        Err(error) => {
            let error = format!("{error:#}");
            tracing::debug!(daemon, what, error, "no answer for a console from the peer");
            None
        }
    }
}

/// The reply to the page for the peer's `answer`: its JSON on `200`, an
/// unknown session on `404`, and a bad gateway that names the peer otherwise.
pub(super) async fn relayed(
    peer: &peer::PeerDescriptor,
    answer: anyhow::Result<(u16, Vec<u8>)>,
) -> Response {
    match answer {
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
