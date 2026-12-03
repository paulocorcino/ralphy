//! Session ownership for close and id-based console opens.

use std::path::PathBuf;

use axum::http::StatusCode;

use crate::{fleet, peer, session};

pub(super) enum Target {
    Local(Box<session::SessionInfo>),
    Peer(Box<peer::PeerDescriptor>, Option<String>),
}

pub(super) type Refused = (StatusCode, String);

pub(super) async fn resolve(
    (id, daemon, repo): (u64, Option<&str>, Option<&str>),
    sessions: &session::SessionManager,
    local: &str,
    peers_dir: PathBuf,
    aliases: &std::collections::BTreeMap<String, String>,
) -> Result<Target, Refused> {
    let (peers, rejects) = peer::read_peer_store(peers_dir).await;
    if let Some(destination) = daemon {
        if destination == local {
            return local_session(id, repo, sessions, local, aliases);
        }
        let peer = peers
            .iter()
            .find(|p| p.daemon_id == destination)
            .ok_or_else(|| {
                (
                    StatusCode::BAD_GATEWAY,
                    fleet::unknown_daemon(destination, &rejects),
                )
            })?;
        return Ok(Target::Peer(
            Box::new(peer.clone()),
            forwarded_repo(repo, destination),
        ));
    }
    let Some(repo) = repo else {
        return local_session(id, None, sessions, local, aliases);
    };
    match fleet::route(repo, local, &peers) {
        fleet::route::Route::Local { .. } => {
            local_session(id, Some(repo), sessions, local, aliases)
        }
        fleet::route::Route::Peer { peer, slug } => {
            if local_session(id, Some(repo), sessions, local, aliases).is_ok() {
                return Err((StatusCode::CONFLICT, "session host is ambiguous".to_owned()));
            }
            Ok(Target::Peer(Box::new(peer.clone()), Some(slug.to_owned())))
        }
        fleet::route::Route::UnknownDaemon { daemon_id } => Err((
            StatusCode::BAD_GATEWAY,
            fleet::unknown_daemon(daemon_id, &rejects),
        )),
    }
}

fn forwarded_repo(repo: Option<&str>, daemon: &str) -> Option<String> {
    let prefix = format!("{daemon}/");
    repo.map(|repo| repo.strip_prefix(&prefix).unwrap_or(repo).to_owned())
}

fn local_session(
    id: u64,
    repo: Option<&str>,
    sessions: &session::SessionManager,
    local: &str,
    aliases: &std::collections::BTreeMap<String, String>,
) -> Result<Target, Refused> {
    let repo = forwarded_repo(repo, local);
    sessions
        .get(id)
        .filter(|info| {
            repo.as_deref().is_none_or(|repo| {
                crate::rekey::canonical_key(repo, aliases)
                    == crate::rekey::canonical_key(&info.repo, aliases)
            })
        })
        .map(|info| Target::Local(Box::new(info)))
        .ok_or_else(unknown_session)
}

pub(super) fn unknown_session() -> Refused {
    (StatusCode::NOT_FOUND, "unknown session".to_owned())
}
