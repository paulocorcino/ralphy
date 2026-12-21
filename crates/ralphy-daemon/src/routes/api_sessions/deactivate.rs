//! `POST /api/sessions/deactivate`: end a console's processes and keep its
//! conversation (ADR-0083 amendment 2026-12-20, D1).

use std::sync::Arc;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::CloseQuery;
use crate::identity;
use crate::peer::join::PeerJoin;
use crate::session::{self, Blocked, DeactivateError};

/// `POST /api/sessions/deactivate?id=<id>[&repo=<repo-ref>]`: deactivate a
/// console of this daemon. A console of a peer is refused for now.
pub(crate) async fn deactivate_route(
    Query(q): Query<CloseQuery>,
    sessions: Arc<session::SessionManager>,
    peers: Arc<PeerJoin>,
    identity: Option<identity::Identity>,
) -> Response {
    let local = identity
        .as_ref()
        .map_or_default(|identity| identity.id.to_string());
    let target = crate::routes::session_target::resolve(
        (q.id, q.daemon.as_deref(), q.repo.as_deref()),
        &sessions,
        &local,
        peers.peers_dir().to_path_buf(),
    )
    .await;
    match target {
        Ok(crate::routes::session_target::Target::Local(_)) => {
            deactivated(sessions.deactivate(q.id).await)
        }
        Ok(crate::routes::session_target::Target::Peer(..)) => (
            StatusCode::CONFLICT,
            "a console of another computer cannot be deactivated yet",
        )
            .into_response(),
        Err(refused) => refused.into_response(),
    }
}

/// The body of the reply to a deactivation that ended cleanly.
fn deactivated_reply() -> serde_json::Value {
    serde_json::json!({ "deactivated": true })
}

/// The reply to a deactivation that ended with `result`.
fn deactivated(result: Result<(), DeactivateError>) -> Response {
    let why = match result {
        Ok(()) => return Json(deactivated_reply()).into_response(),
        Err(DeactivateError::Unknown) => {
            return crate::routes::session_target::unknown_session().into_response()
        }
        Err(DeactivateError::NotOffered) => "this console cannot be deactivated".to_owned(),
        Err(DeactivateError::Blocked(Blocked::CannotContinue)) => {
            "this agent cannot continue its conversation later".to_owned()
        }
        Err(DeactivateError::Blocked(Blocked::Starting)) => {
            "the console is still starting".to_owned()
        }
        Err(DeactivateError::ProcessesLeft(left)) => {
            let reply = format!("the console ended, but {left} of its processes still run");
            return (StatusCode::INTERNAL_SERVER_ERROR, reply).into_response();
        }
    };
    (StatusCode::CONFLICT, why).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deactivation_replies_as_the_page_reads_it() {
        crate::tests::golden::check("api-sessions-deactivate", deactivated_reply(), &[]);
    }

    #[test]
    fn each_outcome_has_its_status() {
        let rows = [
            (Ok(()), StatusCode::OK),
            (Err(DeactivateError::Unknown), StatusCode::NOT_FOUND),
            (Err(DeactivateError::NotOffered), StatusCode::CONFLICT),
            (
                Err(DeactivateError::Blocked(Blocked::Starting)),
                StatusCode::CONFLICT,
            ),
            (
                Err(DeactivateError::ProcessesLeft(2)),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ];
        for (result, want) in rows {
            let shown = format!("{result:?}");
            assert_eq!(deactivated(result).status(), want, "{shown}");
        }
    }
}
