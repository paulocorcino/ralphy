//! `POST /api/sessions/deactivate`: end a console's processes and keep its
//! conversation (ADR-0083 amendment 2026-12-20, D1).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::CloseQuery;
use crate::peer::join::PeerJoin;
use crate::session::{self, Blocked, DeactivateError};
use crate::{identity, peer};

/// `POST /api/sessions/deactivate?id=<id>[&repo=<repo-ref>]`: deactivate a
/// console of this daemon, or ask its peer to.
pub(crate) async fn deactivate_route(
    Query(q): Query<CloseQuery>,
    sessions: Arc<session::SessionManager>,
    peers: Arc<PeerJoin>,
    identity: Option<identity::Identity>,
    desk_path: PathBuf,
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
            let always_on = crate::routes::blocking_read(move || always_on_records(&desk_path))
                .await
                .unwrap_or_default();
            deactivated(sessions.deactivate(q.id, |r| always_on.contains(r)).await)
        }
        Ok(crate::routes::session_target::Target::Peer(peer, repo)) => {
            let reply = deactivate_on_peer(&peer, q.id, repo.as_deref()).await;
            peers.forget(&peer.daemon_id, super::PEER_SESSIONS);
            reply
        }
        Err(refused) => refused.into_response(),
    }
}

/// How long the peer has to deactivate: it waits for the processes to end.
const PEER_DEACTIVATE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Ask the peer that owns the session `id` to deactivate it. Its refusal
/// keeps its words.
async fn deactivate_on_peer(peer: &peer::PeerDescriptor, id: u64, slug: Option<&str>) -> Response {
    let path = super::on_peer::session_path("deactivate", peer, id, slug);
    let body = serde_json::json!({});
    match peer::client::post_json_timeout(peer, &path, &body, PEER_DEACTIVATE_WAIT).await {
        Ok((409, why)) => (
            StatusCode::CONFLICT,
            String::from_utf8_lossy(&why).into_owned(),
        )
            .into_response(),
        answer => super::on_peer::relayed(peer, answer).await,
    }
}

/// The ids of the Always on records of the desk at `path`; none when the
/// desk cannot be read.
fn always_on_records(path: &Path) -> BTreeSet<String> {
    read_always_on(path).unwrap_or_else(|e| {
        tracing::warn!(error = %format!("{e:#}"), "deactivate: desk unreadable");
        BTreeSet::new()
    })
}

/// The ids of the Always on records of the desk at `path`.
pub(crate) fn read_always_on(path: &Path) -> anyhow::Result<BTreeSet<String>> {
    let on = crate::desk::load_from(path)?
        .windows
        .into_iter()
        .filter(|w| w.always_on);
    Ok(on.map(|w| w.id).collect())
}

/// The body of the reply to a deactivation: the console ended. When some of
/// its processes still ran at the end of the wait, `processes_left` says how
/// many.
fn deactivated_reply(left: usize) -> serde_json::Value {
    if left == 0 {
        serde_json::json!({ "deactivated": true })
    } else {
        serde_json::json!({ "deactivated": true, "processes_left": left })
    }
}

/// The reply to a deactivation that ended with `result`.
fn deactivated(result: Result<usize, DeactivateError>) -> Response {
    let why = match result {
        Ok(left) => return Json(deactivated_reply(left)).into_response(),
        Err(DeactivateError::Unknown) => {
            return crate::routes::session_target::unknown_session().into_response()
        }
        Err(DeactivateError::NotOffered) => "this console cannot be deactivated".to_owned(),
        Err(DeactivateError::AlwaysOn) => "an Always on console keeps running".to_owned(),
        Err(DeactivateError::UsedAgain) => "the console is in use".to_owned(),
        Err(DeactivateError::Blocked(Blocked::CannotContinue)) => {
            "this agent cannot continue its conversation later".to_owned()
        }
        Err(DeactivateError::Blocked(Blocked::Starting)) => {
            "the console is still starting".to_owned()
        }
    };
    (StatusCode::CONFLICT, why).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deactivation_replies_as_the_page_reads_it() {
        crate::tests::golden::check("api-sessions-deactivate", deactivated_reply(0), &[]);
    }

    #[test]
    fn the_always_on_records_come_from_the_desk() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("desk.json");
        let window = |id: &str, always_on| crate::desk::DeskRecord {
            id: id.to_owned(),
            always_on,
            ..crate::desk::DeskRecord::default()
        };
        let desk = crate::desk::DeskStore {
            windows: vec![window("rec-on", true), window("rec-off", false)],
            ..crate::desk::DeskStore::default()
        };
        crate::desk::save_to(&desk, &path).expect("the desk saves");
        let on: Vec<String> = always_on_records(&path).into_iter().collect();
        assert_eq!(on, ["rec-on"]);
        assert!(always_on_records(&dir.path().join("none.json")).is_empty());
    }

    #[test]
    fn each_outcome_has_its_status() {
        let rows = [
            (Ok(0), StatusCode::OK),
            (Ok(2), StatusCode::OK),
            (Err(DeactivateError::AlwaysOn), StatusCode::CONFLICT),
            (Err(DeactivateError::Unknown), StatusCode::NOT_FOUND),
            (Err(DeactivateError::NotOffered), StatusCode::CONFLICT),
            (
                Err(DeactivateError::Blocked(Blocked::Starting)),
                StatusCode::CONFLICT,
            ),
        ];
        for (result, want) in rows {
            let shown = format!("{result:?}");
            assert_eq!(deactivated(result).status(), want, "{shown}");
        }
    }
}
