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
