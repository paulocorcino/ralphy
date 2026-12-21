//! `GET /api/sessions/action`: what a click on an inactive console does
//! (ADR-0083 amendment 2026-12-20, D21).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::{checkout, peer, registry, session};

/// Query for `GET /api/sessions/action`: the window record of the console,
/// and the peer that holds it.
#[derive(serde::Deserialize)]
pub(crate) struct ActionQuery {
    pub(crate) record: String,
    #[serde(default)]
    pub(crate) daemon: Option<String>,
}

/// `GET /api/sessions/action?record=<id>[&daemon=<peer>]`: the main action of
/// the inactive console of `record` on this daemon, or on the peer `daemon`.
pub(crate) async fn action_route(
    Query(q): Query<ActionQuery>,
    sessions: Arc<session::SessionManager>,
    registry_path: PathBuf,
    peers_dir: PathBuf,
) -> Response {
    if let Some(daemon) = q.daemon.as_deref().filter(|d| !d.is_empty()) {
        return action_on_peer(peers_dir, daemon, &q.record).await;
    }
    let action = crate::routes::blocking_read(move || {
        sessions.main_action(&q.record, |repo, checkout| {
            folder_exists(&registry_path, repo, checkout)
        })
    })
    .await;
    match action {
        Some(action) => Json(action_reply(action)).into_response(),
        // The page then keeps its plain label.
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The main action the peer `daemon` gives for `record`; `404` when the peer
/// is not known, does not answer, or is older.
async fn action_on_peer(peers_dir: PathBuf, daemon: &str, record: &str) -> Response {
    let (peers, _) = peer::read_peer_store(peers_dir).await;
    let Some(peer) = peers.iter().find(|p| p.daemon_id == daemon) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = format!(
        "/api/sessions/action?record={}",
        crate::routes::encode_query_value(record)
    );
    match peer::client::get(peer, &path).await {
        Ok((200, body)) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            body,
        )
            .into_response(),
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::debug!(daemon, error = %format!("{error:#}"), "no main action from the peer");
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

fn action_reply(action: session::MainAction) -> serde_json::Value {
    serde_json::json!({ "action": action })
}

/// Whether the folder of `checkout` of the registered repo `repo` (its
/// primary tree for `None`) is still there.
pub(crate) fn folder_exists(registry_path: &Path, repo: &str, checkout: Option<&str>) -> bool {
    let Ok(store) = registry::load_from(registry_path) else {
        return false;
    };
    let Some(entry) = store.entry(repo) else {
        return false;
    };
    let primary = PathBuf::from(&entry.path);
    let Some(name) = checkout else {
        return primary.is_dir();
    };
    checkout::resolve(name, |n| checkout::is_linked(&primary, n))
        .ok()
        .and_then(|c| c.confine(&primary).ok())
        .is_some_and(|c| c.cwd().is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_action_replies_as_the_page_reads_it() {
        let reply = action_reply(session::MainAction::Continue);
        crate::tests::golden::check("api-sessions-action", reply, &[]);
    }

    #[test]
    fn a_folder_exists_only_for_a_registered_repo_and_a_known_checkout() {
        let dir = tempfile::tempdir().expect("temp dir");
        let registry_path = dir.path().join("repos.toml");
        let mut store = registry::RegistryStore::default();
        store.upsert("owner/r", &dir.path().to_string_lossy());
        registry::save_to(&store, &registry_path).expect("save the registry");
        assert!(folder_exists(&registry_path, "owner/r", None));
        assert!(!folder_exists(&registry_path, "owner/gone", None));
        assert!(!folder_exists(&registry_path, "owner/r", Some("wt-gone")));
    }
}
