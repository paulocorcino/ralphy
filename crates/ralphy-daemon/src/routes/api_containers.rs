//! `GET /api/containers`: the container engines of this machine with their
//! containers, or the reason they cannot be read (ADR-0105 D9). `?local=1` asks
//! for this daemon only, which is all it answers now.

use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use super::RouterShared;
use crate::containers::{Containers, View};

#[derive(Debug, Default, serde::Deserialize)]
struct ContainersQuery {
    local: Option<u32>,
}

/// The reply of the route. It is a list, so that a daemon that did not answer
/// can have a row of its own.
#[derive(Debug, serde::Serialize)]
struct ContainersReply {
    daemons: [DaemonContainers; 1],
}

#[derive(Debug, serde::Serialize)]
struct DaemonContainers {
    /// The daemon's id; `None` for one with no identity.
    daemon: Option<String>,
    #[serde(flatten)]
    view: View,
}

/// Whether the caller may read what it asks. A machine client, which is a peer
/// daemon, reads only the list of this daemon (ADR-0105 D9, D12).
// The daemon has no console token yet: ADR-0076 brings it, and its refusal here.
fn may_read(query: &ContainersQuery, headers: &HeaderMap) -> bool {
    query.local == Some(1) || !headers.contains_key(header::AUTHORIZATION)
}

async fn answer(containers: &Containers, daemon: Option<String>) -> Response {
    match containers.read().await {
        Ok(view) => {
            let daemons = [DaemonContainers { daemon, view }];
            Json(ContainersReply { daemons }).into_response()
        }
        Err(e) => {
            tracing::warn!(error = format!("{e:#}"), "the containers could not be read");
            let message = "the containers of this machine could not be read";
            (StatusCode::INTERNAL_SERVER_ERROR, message).into_response()
        }
    }
}

pub(crate) fn containers_routes(s: &RouterShared) -> Router {
    let containers = Arc::clone(&s.containers);
    let daemon = s.daemon_id.clone();
    Router::new().route(
        "/api/containers",
        get(
            move |Query(query): Query<ContainersQuery>, headers: HeaderMap| {
                let (containers, daemon) = (Arc::clone(&containers), daemon.clone());
                async move {
                    if !may_read(&query, &headers) {
                        let message = "a machine client reads only the containers of this daemon";
                        return (StatusCode::FORBIDDEN, message).into_response();
                    }
                    answer(&containers, daemon).await
                }
            },
        ),
    )
}
