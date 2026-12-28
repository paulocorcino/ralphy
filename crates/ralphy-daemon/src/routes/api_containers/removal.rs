//! `GET /api/containers/removal`: the plan of a removal in an engine of this daemon, or
//! of the peer that `daemon` names (ADR-0105 D10, D16).

use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Extension;

use super::{bad_target, device_of, gets_engine_text, is_operator, one_reply};
use super::{DetailQuery, Shared};
use crate::containers::EngineKey;
use crate::routes::Caller;

/// Only an operator removes, so only one reads what a removal takes: a page of this
/// daemon, or one of a daemon that relays.
pub(super) async fn get_plan(
    shared: Shared,
    Query(query): Query<DetailQuery>,
    caller: Option<Extension<Caller>>,
    headers: HeaderMap,
) -> Response {
    if !gets_engine_text(&headers) {
        let message = "a machine client reads no removal";
        return (StatusCode::FORBIDDEN, message).into_response();
    }
    let peers = &shared.peers;
    let is_own = query.daemon.is_none() || query.daemon == peers.daemon_id;
    if !is_own && !is_operator(&headers) {
        return bad_target(StatusCode::NOT_FOUND);
    }
    let target = query.target.and_then(|kind| kind.target(&query.id));
    let (Some(engine), Some(target)) = (EngineKey::parse(&query.engine), target) else {
        return bad_target(StatusCode::BAD_REQUEST);
    };
    if is_own {
        let plan = shared.containers.removal_plan(&engine, &target).await;
        return one_reply(plan, (peers.daemon_id.clone(), query), &headers);
    }
    let path = "/api/containers/removal";
    let answer = peers.part(path, &query, &device_of(caller)).await;
    answer.unwrap_or_else(|| bad_target(StatusCode::NOT_FOUND))
}
