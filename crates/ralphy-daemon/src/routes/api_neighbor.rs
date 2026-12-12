//! The neighbor routes of a shared host (ADR-0032 amendment of 2026-11-30, S7):
//! `/api/neighbor` tells this daemon's name, avatar and port, `/api/neighbors`
//! lists the other daemons of the host. Both answer without a login.

use std::path::Path;
use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use super::RouterShared;
use crate::neighbors::{self, Neighbor, NeighborSearch};

pub(crate) fn neighbor_routes(s: &RouterShared) -> Router {
    let identity = s.identity.clone();
    let port = s.bound_port;
    let store = s.registry_path.parent().map(Path::to_path_buf);
    let search = Arc::clone(&s.neighbors);
    Router::new()
        .route(
            "/api/neighbor",
            get(move || {
                let me = identity.current().map(|i| Neighbor {
                    name: i.name,
                    avatar: i.avatar,
                    port,
                });
                std::future::ready(neighbor(me, store.as_deref()))
            }),
        )
        .route(
            "/api/neighbors",
            get(move |headers: HeaderMap| neighbor_list(Arc::clone(&search), headers)),
        )
}

/// This daemon as a neighbor, or 404 when it has no name or is hidden.
fn neighbor(me: Option<Neighbor>, store: Option<&Path>) -> Response {
    let hidden = store.is_some_and(neighbors::hidden_in);
    match me {
        Some(me) if !hidden => Json(me).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The other daemons of this host; none for a request through a tunnel or a
/// proxy, which already reached the daemon it asked for.
async fn neighbor_list(search: Arc<NeighborSearch>, headers: HeaderMap) -> Response {
    let list = if neighbors::is_forwarded(&headers) {
        Vec::new()
    } else {
        search.list().await
    };
    Json(serde_json::json!({ "neighbors": list })).into_response()
}
