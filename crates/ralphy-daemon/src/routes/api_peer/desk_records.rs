//! `POST /api/peer/desk-records`: another daemon says which window records its desk
//! has and which are Always on, and this one removes the inactive consoles of the
//! others.

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};

use crate::peer::desk_records::{DeskRecords, Teller};
use crate::routes::api_telegram::is_machine_bearer;
use crate::routes::RouterShared;

/// The largest body (ADR-0072 D11): a desk has some tens of records of 64 bytes, named twice
/// when each is Always on.
const MAX_BYTES: usize = 64 * 1024;

pub(super) fn desk_records_routes(s: &RouterShared) -> Router {
    tell_peers(s);
    let (sessions, auth) = (Arc::clone(&s.sessions), Arc::clone(&s.auth));
    let take = move |headers: HeaderMap, Json(body): Json<DeskRecords>| {
        let bearer = headers.get(header::AUTHORIZATION);
        let bearer = bearer.and_then(|v| v.to_str().ok());
        let reply = if is_machine_bearer(&auth.policy(), bearer) {
            let told = &body.told;
            sessions.keep_of_desk(&body.daemon_id, &told.records, told.always_on.as_ref());
            Json(serde_json::json!({ "taken": true })).into_response()
        } else {
            // Only a daemon sends its desk records, and it reads the status alone.
            StatusCode::FORBIDDEN.into_response()
        };
        std::future::ready(reply)
    };
    Router::new().route(
        "/api/peer/desk-records",
        post(take).layer(DefaultBodyLimit::max(MAX_BYTES)),
    )
}

/// Tell the peers of this daemon, when it has a name that they can keep.
fn tell_peers(s: &RouterShared) {
    let (Ok(runtime), Some(daemon_id)) =
        (tokio::runtime::Handle::try_current(), s.daemon_id.clone())
    else {
        return;
    };
    let teller = Teller {
        desk_path: s.desk_path.clone(),
        peers_dir: s.peers_dir.clone(),
        daemon_id,
    };
    runtime.spawn(teller.run(s.pushes.subscribe(), s.shutdown.clone()));
}
