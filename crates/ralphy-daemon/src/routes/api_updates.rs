//! `GET /api/updates`: the update job of this daemon (ADR-0036, amendment of 2026-12-29).

use std::sync::Arc;

use axum::routing::get;
use axum::{Json, Router};

use super::RouterShared;

pub(crate) fn host_updates_routes(s: &RouterShared) -> Router {
    let updates = Arc::clone(&s.host_updates);
    let read = move || async move { Json(updates.view()) };
    Router::new().route("/api/updates", get(read))
}
