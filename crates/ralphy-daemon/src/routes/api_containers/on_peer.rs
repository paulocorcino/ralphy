//! The reads of the peers' containers for a page of this daemon (ADR-0105 D9).

use std::path::PathBuf;
use std::time::Duration;

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::future::join_all;
use serde::de::IgnoredAny;
use tokio::time::Instant;

use super::hosts::{Host, HostState};
use super::DetailQuery;
use crate::containers::{ListKind, TargetKind};
use crate::peer::client::{self, PeerStatus, SelfRef};
use crate::peer::{read_peer_store, PeerDescriptor};
use crate::routes::encode_query_value;

/// How long one peer can hold the lists of the others: its probe, its answer and the
/// body together.
const LIST_LIMIT: Duration = Duration::from_secs(12);

/// How long a peer has for one container: it can search for its engines for 3 s, and
/// then wait 10 s for one of them. The page waits 20 s.
const DETAIL_LIMIT: Duration = Duration::from_secs(15);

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
    pub(super) async fn hosts(
        &self,
        (fresh, what): (bool, Option<ListKind>),
        device: &str,
    ) -> Vec<Host> {
        let fresh = if fresh { "&fresh=1" } else { "" };
        let path = format!("/api/containers?local=1{fresh}{}", kind_query(what));
        let (peers, _rejected) = read_peer_store(self.store.clone()).await;
        join_all(peers.iter().map(async |peer| {
            let host = self.list(peer, &path, device).await;
            let host = host.unwrap_or_else(|state| Host::without_engines(None, state));
            Host {
                daemon: Some(peer.daemon_id.clone()),
                ..host
            }
        }))
        .await
    }

    /// The peer's own row, or the state of a peer that gave none. A peer that does not
    /// say who it is within 2 s is not asked. Why a peer gave none is only in the log:
    /// the row does not show it, and to find it can take seconds.
    async fn list(
        &self,
        peer: &PeerDescriptor,
        path: &str,
        device: &str,
    ) -> Result<Host, HostState> {
        let until = Instant::now() + LIST_LIMIT;
        let status = client::probe_undiagnosed(peer, self.me()).await;
        if let Some(state) = HostState::of_peer(&status) {
            tracing::debug!(peer = %peer.daemon_id, state = status.state(), "no containers read");
            return Err(state);
        }
        match client::get_containers(peer, path, device, until).await {
            Ok(answer) => read(answer),
            Err(error) => {
                let why = format!("{error:#}");
                tracing::debug!(peer = %peer.daemon_id, why, "a peer gave no containers");
                Err(HostState::NoAnswer)
            }
        }
    }

    fn me(&self) -> SelfRef<'_> {
        SelfRef {
            port: self.bound_port,
            daemon_id: self.daemon_id.as_deref().unwrap_or_default(),
        }
    }

    /// The answer of the peer that `query` names; `None` when the store has no
    /// such peer.
    pub(super) async fn part(
        &self,
        path: &str,
        query: &DetailQuery,
        device: &str,
    ) -> Option<Response> {
        let daemon = query.daemon.as_deref()?;
        let (peers, _rejected) = read_peer_store(self.store.clone()).await;
        let peer = peers.iter().find(|peer| peer.daemon_id == daemon)?;
        let target = query.target.map(TargetKind::as_str);
        let target = target.map_or_else(String::new, |target| format!("&target={target}"));
        let path = format!(
            "{}?daemon={}&engine={}&id={}{}{}",
            path,
            encode_query_value(daemon),
            encode_query_value(&query.engine),
            encode_query_value(&query.id),
            kind_query(query.kind.map(ListKind::from)),
            target,
        );
        Some(match self.ask(peer, &path, device).await {
            Ok((status, body)) => passed_on(status, body),
            Err(said) => (StatusCode::BAD_GATEWAY, said).into_response(),
        })
    }

    /// The status and the body, or what a person reads about a peer with none.
    async fn ask(
        &self,
        peer: &PeerDescriptor,
        path: &str,
        device: &str,
    ) -> Result<(u16, Vec<u8>), String> {
        let status = client::probe(peer, self.me()).await;
        if status != PeerStatus::Reachable {
            tracing::debug!(peer = %peer.daemon_id, state = status.state(), "no container read");
            return Err(status.diagnosis(&peer.environment));
        }
        let until = Instant::now() + DETAIL_LIMIT;
        match client::get_containers(peer, path, device, until).await {
            Ok(answer) => Ok(answer),
            Err(error) => {
                let why = format!("{error:#}");
                tracing::debug!(peer = %peer.daemon_id, why, "a peer gave no container");
                Err(client::transport_failed(peer, why).await)
            }
        }
    }
}

/// The `kind` of a query to a peer, after its other parameters.
fn kind_query(what: Option<ListKind>) -> &'static str {
    match what {
        None => "",
        Some(ListKind::Images) => "&kind=images",
        Some(ListKind::Volumes) => "&kind=volumes",
        Some(ListKind::Networks) => "&kind=networks",
        Some(ListKind::Counts) => "&kind=counts",
    }
}

fn read((status, body): (u16, Vec<u8>)) -> Result<Host, HostState> {
    match status {
        200 => {}
        401 | 403 => return Err(HostState::TokenRefused),
        404 => return Err(HostState::NeedsUpdate),
        _ => return Err(HostState::NoAnswer),
    }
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
