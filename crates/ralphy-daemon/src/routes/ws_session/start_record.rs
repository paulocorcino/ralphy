//! `POST /api/sessions/start`: start the console of a desk record with no
//! page open, for `ralphy console continue` and `new` (ADR-0083 amendment
//! 2026-12-20, D20, D24).

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};

use super::always_on::{is_local, query_for};
use super::refuse::Refusal;
use super::upgrade::{Open, Opened};
use super::{SessionHost, SessionQuery};
use crate::audit::Audit;
use crate::desk::{self, DeskRecord};
use crate::routes::audit_layer::{Caller, SocketAudit};
use crate::routes::{blocking_read, folder_exists, RouterShared};
use crate::session::{MainAction, SessionId};
use crate::wording::failure_message;

/// Query for `POST /api/sessions/start`: the desk record, and what to do.
#[derive(serde::Deserialize)]
pub(crate) struct StartQuery {
    record: String,
    action: MainAction,
}

/// Why the console of a record did not start.
#[derive(Debug, PartialEq, Eq)]
enum NotStarted {
    /// The desk has no such record.
    Unknown,
    /// The desk could not be read.
    DeskUnreadable,
    /// The console belongs to another daemon.
    Elsewhere,
    /// The console has no conversation that can continue.
    CannotContinue,
    /// The launch was refused, with its reason.
    Refused(String),
}

/// What a start reads: the desk file and the sessions it starts in.
struct Starter {
    desk_path: PathBuf,
    host: SessionHost,
    who: SocketAudit,
}

impl Starter {
    /// Do `action` on the console of the desk record `id`.
    async fn start(self, id: String, action: MainAction) -> Result<(), NotStarted> {
        let record = self.record(id).await?;
        let live = self.live(&record.id);
        let query = match (action, live) {
            // A second Continue finds the session of the first one (D23).
            (MainAction::Continue, Some(_)) => return Ok(()),
            (MainAction::Continue, None) => {
                self.check_can_continue(&record.id).await?;
                clicked(&record)
            }
            (MainAction::StartNew, live) => {
                if let Some(id) = live {
                    self.host.sessions.close(id);
                }
                SessionQuery {
                    new: Some(1),
                    ..clicked(&record)
                }
            }
        };
        // The attachment is dropped: a page joins the session by its record.
        match Open::new(query, self.host, self.who).decide().await {
            Opened::Session { .. } => Ok(()),
            Opened::Refused(Refusal::Refuse { message, .. }) => Err(NotStarted::Refused(message)),
            Opened::Refused(Refusal::Fail(failure, _)) => {
                Err(NotStarted::Refused(failure_message(&failure)))
            }
            Opened::Refused(Refusal::Supersede { .. }) | Opened::Relay(_) => {
                Err(NotStarted::Elsewhere)
            }
        }
    }

    /// The desk record `id`, when its console belongs to this daemon.
    async fn record(&self, id: String) -> Result<DeskRecord, NotStarted> {
        let path = self.desk_path.clone();
        let desk = match blocking_read(move || desk::load_from(&path)).await {
            Some(Ok(desk)) => desk,
            Some(Err(error)) => {
                tracing::warn!(error = %format!("{error:#}"), "start: desk unreadable");
                return Err(NotStarted::DeskUnreadable);
            }
            None => return Err(NotStarted::DeskUnreadable),
        };
        let record = desk
            .windows
            .into_iter()
            .find(|w| w.id == id)
            .ok_or(NotStarted::Unknown)?;
        let me = self.host.identity.current().map(|i| i.id.to_string());
        if is_local(&record, me.as_deref()) {
            Ok(record)
        } else {
            Err(NotStarted::Elsewhere)
        }
    }

    fn live(&self, record: &str) -> Option<SessionId> {
        let sessions = self.host.sessions.list();
        let live = sessions
            .iter()
            .find(|s| s.record.as_deref() == Some(record));
        live.map(|s| s.id)
    }

    /// A Continue never becomes a new conversation (D24).
    async fn check_can_continue(&self, record: &str) -> Result<(), NotStarted> {
        let sessions = Arc::clone(&self.host.sessions);
        let registry_path = self.host.registry_path.clone();
        let record = record.to_owned();
        let action = blocking_read(move || {
            sessions.main_action(&record, |repo, checkout| {
                folder_exists(&registry_path, repo, checkout)
            })
        })
        .await;
        match action {
            Some(MainAction::Continue) => Ok(()),
            Some(MainAction::StartNew) | None => Err(NotStarted::CannotContinue),
        }
    }
}

/// The launch of `record`, in front of the daemon's own starts.
fn clicked(record: &DeskRecord) -> SessionQuery {
    SessionQuery {
        background: false,
        ..query_for(record)
    }
}

fn started_reply() -> serde_json::Value {
    serde_json::json!({ "started": true })
}

/// The reply to a start that ended with `result`.
fn started(result: Result<(), NotStarted>) -> Response {
    let (status, why) = match result {
        Ok(()) => return Json(started_reply()).into_response(),
        Err(NotStarted::Unknown) => (StatusCode::NOT_FOUND, String::new()),
        Err(NotStarted::DeskUnreadable) => (StatusCode::INTERNAL_SERVER_ERROR, String::new()),
        Err(NotStarted::Elsewhere) => {
            let why = "this console belongs to another daemon";
            (StatusCode::CONFLICT, why.to_owned())
        }
        Err(NotStarted::CannotContinue) => {
            let why = "this console has no conversation that can continue";
            (StatusCode::CONFLICT, why.to_owned())
        }
        Err(NotStarted::Refused(why)) => (StatusCode::CONFLICT, why),
    };
    (status, why).into_response()
}

/// `POST /api/sessions/start?record=<id>&action=<continue|start_new>`.
pub(crate) fn start_routes(s: &RouterShared) -> Router {
    Router::new().route(
        "/api/sessions/start",
        post({
            let desk_path = s.desk_path.clone();
            let host = SessionHost::of(s);
            let audit: Arc<Audit> = Arc::clone(&s.audit);
            move |Query(q): Query<StartQuery>, caller: Option<axum::Extension<Caller>>| {
                let starter = Starter {
                    desk_path: desk_path.clone(),
                    host: host.clone(),
                    who: SocketAudit::of(Arc::clone(&audit), caller),
                };
                async move { started(starter.start(q.record, q.action).await) }
            }
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_replies_as_the_command_reads_it() {
        crate::tests::golden::check("api-sessions-start", started_reply(), &[]);
    }

    #[test]
    fn each_refused_start_has_its_status() {
        let rows = [
            (NotStarted::Unknown, StatusCode::NOT_FOUND),
            (
                NotStarted::DeskUnreadable,
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
            (NotStarted::Elsewhere, StatusCode::CONFLICT),
            (NotStarted::CannotContinue, StatusCode::CONFLICT),
            (NotStarted::Refused("no".to_owned()), StatusCode::CONFLICT),
        ];
        for (why, status) in rows {
            let row = format!("{why:?}");
            assert_eq!(started(Err(why)).status(), status, "{row}");
        }
    }
}
