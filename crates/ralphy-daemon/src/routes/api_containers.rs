//! `GET /api/containers`: the container engines of this machine with their
//! containers, or the reason they cannot be read (ADR-0105 D9). `?local=1` asks
//! for this daemon only, which is all it answers now. `fresh=1` asks for a new
//! search, and `only=state` for the switch alone, with no engine.
//!
//! `GET /api/containers/detail?daemon=&engine=&id=`: one container of this daemon,
//! which a `daemon` that is not here names too.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};

use super::RouterShared;
use crate::containers::{Containers, Detail, EngineKey, ObjectId, Search, View};
use crate::wording::{failure_reply, DaemonFailure};

#[derive(Debug, Default, serde::Deserialize)]
struct ContainersQuery {
    local: Option<u32>,
    fresh: Option<u32>,
    only: Option<Only>,
}

/// The one part of the reply that a caller can ask alone.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Only {
    State,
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

#[derive(Debug, Default, serde::Deserialize)]
struct DetailQuery {
    daemon: Option<String>,
    #[serde(default)]
    engine: String,
    #[serde(default)]
    id: String,
}

/// The reply of the detail route, with what was asked: a late reply is told from
/// that of the container the page shows now.
#[derive(Debug, serde::Serialize)]
struct DetailReply {
    daemon: Option<String>,
    engine: String,
    id: String,
    #[serde(flatten)]
    detail: Detail,
}

/// Whether the caller may read what it asks. A machine client, which is a peer
/// daemon, reads only the list of this daemon (ADR-0105 D9, D12).
// The daemon has no console token yet: ADR-0076 brings it, and its refusal here.
fn may_read(query: &ContainersQuery, headers: &HeaderMap) -> bool {
    query.local == Some(1) || is_operator(headers)
}

fn is_operator(headers: &HeaderMap) -> bool {
    !headers.contains_key(header::AUTHORIZATION)
}

async fn view(containers: &Containers, query: &ContainersQuery) -> anyhow::Result<View> {
    let search = if query.fresh == Some(1) {
        Search::New
    } else {
        Search::Kept
    };
    match query.only {
        Some(Only::State) => Ok(containers.switch()),
        None => containers.read(search).await,
    }
}

async fn answer(
    containers: &Containers,
    query: &ContainersQuery,
    (daemon, is_operator): (Option<String>, bool),
) -> Response {
    match view(containers, query).await {
        Ok(view) => {
            let view = if is_operator {
                view
            } else {
                view.without_engine_text()
            };
            let daemons = [DaemonContainers { daemon, view }];
            Json(ContainersReply { daemons }).into_response()
        }
        Err(e) => not_read(&e),
    }
}

fn not_read(error: &anyhow::Error) -> Response {
    let error = format!("{error:#}");
    tracing::warn!(error, "the containers could not be read");
    let message = "the containers of this machine could not be read";
    (StatusCode::INTERNAL_SERVER_ERROR, message).into_response()
}

fn bad_target(status: StatusCode) -> Response {
    let failure = DaemonFailure::ContainersBadTarget.failure(&[]);
    (status, Json(failure_reply(&failure))).into_response()
}

/// The shapes are checked before anything reads an engine (ADR-0105 D10).
async fn detail(
    containers: &Containers,
    query: DetailQuery,
    (own, is_operator): (Option<String>, bool),
) -> Response {
    if query.daemon.is_some() && query.daemon != own {
        return bad_target(StatusCode::NOT_FOUND);
    }
    let ids = (EngineKey::parse(&query.engine), ObjectId::parse(&query.id));
    let (Some(engine), Some(id)) = ids else {
        return bad_target(StatusCode::BAD_REQUEST);
    };
    match containers.detail(&engine, &id).await {
        Ok(detail) => Json(DetailReply {
            daemon: own,
            engine: query.engine,
            id: query.id,
            detail: if is_operator {
                detail
            } else {
                detail.without_engine_text()
            },
        })
        .into_response(),
        Err(e) => not_read(&e),
    }
}

pub(crate) fn containers_routes(s: &RouterShared) -> Router {
    let state = (Arc::clone(&s.containers), s.daemon_id.clone());
    Router::new()
        .route("/api/containers", get(get_list))
        .route("/api/containers/detail", get(get_detail))
        .with_state(state)
}

type Shared = State<(Arc<Containers>, Option<String>)>;

async fn get_list(
    State((containers, daemon)): Shared,
    Query(query): Query<ContainersQuery>,
    headers: HeaderMap,
) -> Response {
    if !may_read(&query, &headers) {
        let message = "a machine client reads only the containers of this daemon";
        return (StatusCode::FORBIDDEN, message).into_response();
    }
    answer(&containers, &query, (daemon, is_operator(&headers))).await
}

/// A machine client may read it: it is of this daemon only.
async fn get_detail(
    State((containers, daemon)): Shared,
    Query(query): Query<DetailQuery>,
    headers: HeaderMap,
) -> Response {
    detail(&containers, query, (daemon, is_operator(&headers))).await
}
