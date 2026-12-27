//! The reads of the peers' containers for a page of this daemon (ADR-0105 D9).

use std::path::PathBuf;

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::future::join_all;
use serde::de::IgnoredAny;

use super::hosts::{Host, HostState};
use super::DetailQuery;
use crate::peer::client::{self, PeerStatus, SelfRef};
use crate::peer::{read_peer_store, PeerDescriptor};
use crate::routes::encode_query_value;

/// The peers of this daemon, and how it asks them.
#[derive(Clone)]
pub(super) struct Peers {
    /// The folder of the peer store.
    pub(super) store: PathBuf,
    pub(super) bound_port: u16,
    pub(super) daemon_id: Option<String>,
}

#[derive(serde::Deserialize)]
struct PeerReply {
    daemons: Vec<Host>,
}

impl Peers {
    /// The row of each peer, also of one that did not answer. The answers are not
    /// kept as those of `PeerJoin` are: a page reads again because a list changed.
    pub(super) async fn hosts(&self, fresh: bool, device: &str) -> Vec<Host> {
        let path = if fresh {
            "/api/containers?local=1&fresh=1"
        } else {
            "/api/containers?local=1"
        };
        let (peers, _rejected) = read_peer_store(self.store.clone()).await;
        join_all(peers.iter().map(async |peer| {
            let answer = self.ask(peer, path, device).await;
            let host = read(answer).unwrap_or_else(|state| Host::without_engines(None, state));
            Host {
                daemon: Some(peer.daemon_id.clone()),
                ..host
            }
        }))
        .await
    }

    /// The answer of the peer that `query` names; `None` when the store has no
    /// such peer.
    pub(super) async fn detail(&self, query: &DetailQuery, device: &str) -> Option<Response> {
        let daemon = query.daemon.as_deref()?;
        let (peers, _rejected) = read_peer_store(self.store.clone()).await;
        let peer = peers.iter().find(|peer| peer.daemon_id == daemon)?;
        let path = format!(
            "/api/containers/detail?daemon={}&engine={}&id={}",
            encode_query_value(daemon),
            encode_query_value(&query.engine),
            encode_query_value(&query.id),
        );
        Some(match self.ask(peer, &path, device).await {
            Ok((status, body)) => passed_on(status, body),
            Err(said) => (StatusCode::BAD_GATEWAY, said).into_response(),
        })
    }

    /// The status and the body, or what a person reads about a peer with none. A
    /// peer that does not say who it is within 2 s is not asked: it would hold the
    /// rows of the others for as long as a read can take.
    async fn ask(
        &self,
        peer: &PeerDescriptor,
        path: &str,
        device: &str,
    ) -> Result<(u16, Vec<u8>), String> {
        let me = SelfRef {
            port: self.bound_port,
            daemon_id: self.daemon_id.as_deref().unwrap_or_default(),
        };
        let status = client::probe(peer, me).await;
        if status != PeerStatus::Reachable {
            tracing::debug!(peer = %peer.daemon_id, state = status.state(), "no containers read");
            return Err(status.diagnosis(&peer.environment));
        }
        match client::get_containers(peer, path, device).await {
            Ok(answer) => Ok(answer),
            Err(error) => {
                let why = format!("{error:#}");
                tracing::debug!(peer = %peer.daemon_id, why, "a peer gave no containers");
                Err(client::transport_failed(peer, why).await)
            }
        }
    }
}

/// The peer's own row, or the state of a peer that gave none.
fn read(answer: Result<(u16, Vec<u8>), String>) -> Result<Host, HostState> {
    let body = match answer {
        Ok((200, body)) => body,
        Ok((404, _)) => return Err(HostState::NeedsUpdate),
        Ok(_) | Err(_) => return Err(HostState::NoAnswer),
    };
    let reply = serde_json::from_slice::<PeerReply>(&body);
    let host = reply.map(|reply| reply.daemons.into_iter().next());
    host.inspect_err(|error| tracing::warn!(%error, "a peer's containers could not be read"))
        .ok()
        .flatten()
        .ok_or(HostState::NoAnswer)
}

/// The peer's answer for the page. A refused token is one of this daemon: the page
/// must not take it for the end of its own login.
fn passed_on(status: u16, body: Vec<u8>) -> Response {
    let status = match StatusCode::from_u16(status) {
        Ok(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) | Err(_) => StatusCode::BAD_GATEWAY,
        Ok(status) => status,
    };
    let kind = if serde_json::from_slice::<IgnoredAny>(&body).is_ok() {
        "application/json"
    } else {
        "text/plain; charset=utf-8"
    };
    (status, [(header::CONTENT_TYPE, kind)], body).into_response()
}
