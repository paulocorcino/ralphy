//! The peer rows of `GET /api/cloud-storage` and the vault space switch of a peer (ADR-0103
//! amendment 2026-12-14): each peer's cloud state comes from its own vault list, and its
//! switch is written on the peer, where it is the peer operator's consent.

use std::collections::HashMap;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use super::restore_peer::{peer_named, relay, VAULTS_PATH};
use super::{CloudShared, SpaceReply, SPACE_PATH};
use crate::peer::join::{PeerAnswer, PeerJoin};
use crate::peer::PeerDescriptor;
use crate::vault::{ListedState, VaultList};

/// One peer in the reply of `GET /api/cloud-storage`.
#[derive(Debug, serde::Serialize)]
pub(crate) struct PeerReply {
    pub(crate) daemon_id: String,
    pub(crate) name: String,
    pub(crate) cloud: PeerCloud,
}

/// What this daemon knows of the cloud copies of a peer.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub(crate) enum PeerCloud {
    /// This daemon sends, or may send, the vaults of the peer.
    Served {
        vault_space: bool,
        vaults: Vec<RowVault>,
    },
    /// The peer sends by itself.
    OwnConnection,
    /// Another main daemon holds the cloud claim on the peer: its name, else its id.
    SentBy { main: String },
    /// The peer did not answer with a vault list.
    NoAnswer,
    /// The peer answered 404: its version has no vault list.
    Update,
}

/// One vault of a served peer, as its row shows it.
#[derive(Debug, serde::Serialize)]
pub(crate) struct RowVault {
    folder: String,
    state: ListedState,
    sent_at: Option<String>,
    error: Option<String>,
}

/// The row of each peer, by name.
pub(super) async fn peer_rows(c: &CloudShared) -> Vec<PeerReply> {
    let answers = c.peers.ask(VAULTS_PATH).await;
    let names: HashMap<String, String> = answers
        .iter()
        .map(|(peer, _)| (peer.daemon_id.clone(), peer.name.clone()))
        .collect();
    let me = c.daemon_id.as_deref();
    let mut rows: Vec<PeerReply> = answers
        .iter()
        .map(|(peer, answer)| PeerReply {
            cloud: cloud_of(peer, answer, me, &names),
            daemon_id: peer.daemon_id.clone(),
            name: peer.name.clone(),
        })
        .collect();
    rows.sort_by(|a, b| (&a.name, &a.daemon_id).cmp(&(&b.name, &b.daemon_id)));
    rows
}

/// The state `answer` of `peer` gives to the daemon `me`; `names` are the peers by id.
fn cloud_of(
    peer: &PeerDescriptor,
    answer: &PeerAnswer,
    me: Option<&str>,
    names: &HashMap<String, String>,
) -> PeerCloud {
    match answer {
        PeerAnswer::Answered { status: 404, .. } => PeerCloud::Update,
        PeerAnswer::Answered { status: 200, body } => {
            match serde_json::from_slice::<VaultList>(body) {
                Ok(list) => listed(list, me, names),
                Err(e) => {
                    let id = &peer.daemon_id;
                    tracing::debug!(daemon_id = %id, error = %e, "a vault list is unreadable");
                    PeerCloud::NoAnswer
                }
            }
        }
        PeerAnswer::Answered { .. } | PeerAnswer::Unanswered { .. } => PeerCloud::NoAnswer,
    }
}

/// The state of a peer whose vault list is `list`, seen by the daemon `me`.
fn listed(list: VaultList, me: Option<&str>, names: &HashMap<String, String>) -> PeerCloud {
    if list.own_connection {
        return PeerCloud::OwnConnection;
    }
    match list.main {
        Some(main) if me != Some(main.as_str()) => PeerCloud::SentBy {
            main: names.get(&main).cloned().unwrap_or(main),
        },
        Some(_) | None => PeerCloud::Served {
            vault_space: list.vault_space,
            vaults: list
                .vaults
                .into_iter()
                .map(|v| RowVault {
                    folder: v.folder,
                    state: v.state,
                    sent_at: v.sent_at,
                    error: v.error,
                })
                .collect(),
        },
    }
}

/// `POST /api/cloud-storage/space` for the peer `daemon_id`: the peer's own route writes its
/// switch, and its answer is passed on.
pub(super) async fn space_on(peers: &PeerJoin, daemon_id: &str, vaults: bool) -> Response {
    let Some(peer) = peer_named(peers, daemon_id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let body = serde_json::json!({ "vaults": vaults });
    let answer = relay::<SpaceReply>(&peer, SPACE_PATH, &body, None).await;
    peers.forget(daemon_id, VAULTS_PATH);
    answer
}

#[cfg(test)]
mod tests;
