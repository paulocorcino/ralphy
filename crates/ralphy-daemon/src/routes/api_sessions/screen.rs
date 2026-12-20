//! `GET /api/sessions/screen`: the screen saved for a console, here or on its peer.

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::{peer, session};

/// Query for `GET /api/sessions/screen`: the window record of the console,
/// and the peer that may hold its screen.
#[derive(serde::Deserialize)]
pub(crate) struct ScreenQuery {
    pub(crate) record: String,
    #[serde(default)]
    pub(crate) daemon: Option<String>,
}

/// `GET /api/sessions/screen?record=<id>[&daemon=<peer>]`: the text of the
/// screen saved for the console of `record` (ADR-0083 D13), by this daemon or
/// else by the peer `daemon`, or `404`.
pub(crate) async fn screen_route(
    Query(q): Query<ScreenQuery>,
    sessions: &session::SessionManager,
    peers_dir: std::path::PathBuf,
) -> Response {
    if let Some(text) = sessions.saved_screen_text(&q.record) {
        return screen_text(text);
    }
    match q.daemon.filter(|d| !d.is_empty()) {
        Some(daemon) => screen_on_peer(peers_dir, &daemon, &q.record).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn screen_text(text: String) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        text,
    )
        .into_response()
}

/// The screen the peer `daemon` saved for `record`; `404` when it has none,
/// is not known, or does not answer.
async fn screen_on_peer(peers_dir: std::path::PathBuf, daemon: &str, record: &str) -> Response {
    let (peers, _) = peer::read_peer_store(peers_dir).await;
    let Some(peer) = peers.iter().find(|p| p.daemon_id == daemon) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = format!(
        "/api/sessions/screen?record={}",
        super::super::encode_query_value(record)
    );
    match peer::client::get(peer, &path).await {
        Ok((200, body)) => screen_text(String::from_utf8_lossy(&body).into_owned()),
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::debug!(
                daemon,
                error = %format!("{error:#}"),
                "no saved screen from the peer"
            );
            StatusCode::NOT_FOUND.into_response()
        }
    }
}
