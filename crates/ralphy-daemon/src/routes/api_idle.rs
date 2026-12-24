//! `GET /api/sessions/idle` and `POST /api/sessions/idle/deactivate`: the
//! idle agent consoles of this daemon now, and the end of the ones the
//! operator saw (ADR-0083 amendment 2026-12-23 (3)). A peer lists its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::future::BoxFuture;

use crate::auto_sleep::{deactivate_all, idle_now, IdleConsole, IdleNow, Listed, Look};
use crate::session::SessionManager;

/// What the two routes read.
#[derive(Clone)]
struct Idle<L> {
    sessions: Arc<SessionManager>,
    desk: PathBuf,
    look: L,
}

/// The largest deactivate body the route reads (ADR-0072 D11): a time and one
/// id of at most 20 digits for each console, so more than 700 consoles.
const LISTED_MAX_BYTES: usize = 16 * 1024;

impl<L: Fn() -> BoxFuture<'static, Option<Look>>> Idle<L> {
    /// `None` when the desk cannot be read: an Always on console could end.
    async fn now(&self) -> Option<IdleNow> {
        let look = (self.look)().await?;
        let sessions = Arc::clone(&self.sessions);
        super::blocking_read(move || idle_now(&sessions, &look, SystemTime::now())).await
    }

    async fn list(self) -> Response {
        let Some(now) = self.now().await else {
            return not_read();
        };
        let desk = self.desk;
        let names = super::blocking_read(move || names(&desk)).await;
        Json(list_body(&now, &names.unwrap_or_default())).into_response()
    }

    async fn deactivate(self, list: Listed) -> Response {
        let Some(now) = self.now().await else {
            return not_read();
        };
        let ended = deactivate_all(&self.sessions, now.idle, &list).await;
        Json(ended_body(ended, list.ids.len())).into_response()
    }
}

fn not_read() -> Response {
    let why = "the idle consoles could not be read; the daemon log has the cause";
    (StatusCode::INTERNAL_SERVER_ERROR, why).into_response()
}

/// The name of each console in the workbench, by its desk record.
fn names(desk: &Path) -> HashMap<String, String> {
    let windows = crate::desk::load_from(desk).map_or_else(
        |e| {
            tracing::warn!(error = %format!("{e:#}"), "idle consoles: names unreadable");
            Vec::new()
        },
        |desk| desk.windows,
    );
    windows
        .into_iter()
        .filter_map(|w| Some((w.id, w.console_name?)))
        .collect()
}

fn list_body(now: &IdleNow, names: &HashMap<String, String>) -> serde_json::Value {
    let row = |console: &IdleConsole| {
        let info = &console.info;
        let shown = info.record.as_ref().and_then(|record| names.get(record));
        serde_json::json!({
            "id": info.id,
            "name": shown.or(info.name.as_ref()).unwrap_or(&info.repo),
            "idle_minutes": console.idle(now.at).as_secs() / 60,
        })
    };
    serde_json::json!({
        "listed_at": now.listed_at(),
        "idle": now.idle.iter().map(row).collect::<Vec<_>>(),
        "awake": now.awake,
    })
}

/// `stayed` counts the chosen consoles that did not end: each was used again,
/// or something holds it now.
fn ended_body(ended: usize, chosen: usize) -> serde_json::Value {
    serde_json::json!({ "deactivated": ended, "stayed": chosen.saturating_sub(ended) })
}

/// The two routes, over the consoles `sessions` and the desk file `desk`.
pub(crate) fn idle_routes<L>(sessions: Arc<SessionManager>, desk: PathBuf, look: L) -> Router
where
    L: Fn() -> BoxFuture<'static, Option<Look>> + Clone + Send + Sync + 'static,
{
    let idle = Idle {
        sessions,
        desk,
        look,
    };
    let list = idle.clone();
    Router::new()
        .route("/api/sessions/idle", get(move || list.clone().list()))
        .route(
            "/api/sessions/idle/deactivate",
            post(move |Json(list): Json<Listed>| idle.clone().deactivate(list))
                .layer(DefaultBodyLimit::max(LISTED_MAX_BYTES)),
        )
}

#[cfg(test)]
mod tests;
