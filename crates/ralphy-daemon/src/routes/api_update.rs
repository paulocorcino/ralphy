//! `POST /api/release/update`: the ADE asks for the update of this computer (ADR-0056 §11).

use std::path::PathBuf;

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::dispatch::ProcessSpawner;
use crate::own_update::{self, NotStarted};

pub(crate) async fn release_update_route(
    release_store: Option<PathBuf>,
    headers: HeaderMap,
) -> Response {
    // A bearer token is how a machine client authenticates. The update ends
    // every console, so it is an operator action.
    if headers.contains_key(header::AUTHORIZATION) {
        return (
            StatusCode::FORBIDDEN,
            "only the operator can start the update, not a machine client",
        )
            .into_response();
    }
    let Some(store) = release_store.filter(|store| own_update::offered_in(store)) else {
        return (
            StatusCode::CONFLICT,
            "this daemon cannot update from the ADE; run `ralphy update` in a terminal",
        )
            .into_response();
    };
    let started =
        tokio::task::spawn_blocking(move || own_update::start(&ProcessSpawner, &store)).await;
    match started {
        Ok(Ok(())) => {
            own_update::end_this_daemon();
            Json(serde_json::json!({ "restarting": true })).into_response()
        }
        Ok(Err(NotStarted::Running)) => {
            (StatusCode::CONFLICT, "an update is already running").into_response()
        }
        Ok(Err(NotStarted::Failed(why))) => {
            (StatusCode::INTERNAL_SERVER_ERROR, why).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e, "the update task did not complete");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "the update task did not complete",
            )
                .into_response()
        }
    }
}
