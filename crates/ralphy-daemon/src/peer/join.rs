//! The join of the peers' answers: one question asked of every peer at the
//! same time, and the peers that did not answer named, never read as "nothing
//! there". `/api/sessions`, `/api/attention`, `/api/telegram` and the
//! attention tick read their peers through one [`PeerJoin`], so their reads
//! of one peer and path share one request.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::response::Response;

use super::read_peer_store;
use super::PeerDescriptor;
use crate::attention::AttentionList;
use crate::single_flight::SingleFlight;

/// The response header of a joined reply that names, comma-separated, the
/// peers whose part the reply does not hold because they did not answer.
/// Absent when every peer answered.
pub(crate) const UNANSWERED_HEADER: &str = "x-ralphy-unanswered";

/// The path of a peer's own attention list.
pub(crate) const PEER_ATTENTION: &str = "/api/attention?local=1";

/// How long a peer's answer to one path is kept for the next reader.
pub(crate) const PEER_JOIN_TTL: Duration = Duration::from_secs(1);

/// What one peer said to one request.
#[derive(Debug)]
pub(crate) enum PeerAnswer {
    /// The peer answered with this HTTP status and body.
    Answered { status: u16, body: Vec<u8> },
    /// The peer gave no answer: it could not be reached, or it timed out.
    Unanswered { reason: String },
}

impl PeerAnswer {
    /// The body of a 200 answer.
    pub(crate) fn ok_body(&self) -> Option<&[u8]> {
        match self {
            PeerAnswer::Answered { status: 200, body } => Some(body),
            PeerAnswer::Answered { .. } | PeerAnswer::Unanswered { .. } => None,
        }
    }
}

/// The requests to the peers in flight or kept, by peer daemon id and path.
type PeerFlight = SingleFlight<(String, String), Arc<PeerAnswer>>;

/// Asks the peers of one peers folder, and shares each request to a peer and
/// path with every reader that asks the same within [`PEER_JOIN_TTL`].
#[derive(Debug)]
pub(crate) struct PeerJoin {
    peers_dir: PathBuf,
    flight: PeerFlight,
}

impl PeerJoin {
    pub(crate) fn new(peers_dir: PathBuf) -> Self {
        Self {
            peers_dir,
            flight: SingleFlight::new(PEER_JOIN_TTL),
        }
    }

    /// The peers folder this join reads. Empty for a daemon built with no store.
    pub(crate) fn peers_dir(&self) -> &Path {
        &self.peers_dir
    }

    /// Ends the kept answer of the peer `daemon_id` to `path`: a change this
    /// daemon made on the peer shows on the next read.
    pub(crate) fn forget(&self, daemon_id: &str, path: &str) {
        self.flight.forget(&(daemon_id.to_owned(), path.to_owned()));
    }

    /// The answer of each peer to `GET <path>`, asked at the same time.
    pub(crate) async fn ask(&self, path: &str) -> Vec<(PeerDescriptor, Arc<PeerAnswer>)> {
        let (peers, _) = read_peer_store(self.peers_dir.clone()).await;
        futures_util::future::join_all(peers.into_iter().map(|peer| async move {
            let answer = self.answer_of(&peer, path).await;
            if let PeerAnswer::Unanswered { reason } = answer.as_ref() {
                tracing::debug!(daemon_id = %peer.daemon_id, %reason, "a peer did not answer");
            }
            (peer, answer)
        }))
        .await
    }

    async fn answer_of(&self, peer: &PeerDescriptor, path: &str) -> Arc<PeerAnswer> {
        let key = (peer.daemon_id.clone(), path.to_owned());
        let (asked, path) = (peer.clone(), path.to_owned());
        let read = move || async move { Ok(Arc::new(ask_one(&asked, &path).await)) };
        match self.flight.get(key, read).await {
            Ok(answer) => answer,
            Err(e) => Arc::new(PeerAnswer::Unanswered {
                reason: e.to_string(),
            }),
        }
    }
}

/// One request to `peer`, with no sharing.
async fn ask_one(peer: &PeerDescriptor, path: &str) -> PeerAnswer {
    match super::client::get(peer, path).await {
        Ok((status, body)) => PeerAnswer::Answered { status, body },
        Err(e) => PeerAnswer::Unanswered {
            reason: format!("{e:#}"),
        },
    }
}

/// Name the peers in `unanswered` in the reply's `x-ralphy-unanswered`. It
/// is a header, not a body field: the body stays the shape every reader and
/// the peer-to-peer `?local=1` form already parse.
pub(crate) fn name_unanswered(response: &mut Response, unanswered: &[String]) {
    if unanswered.is_empty() {
        return;
    }
    match unanswered.join(",").parse() {
        Ok(value) => {
            response.headers_mut().insert(UNANSWERED_HEADER, value);
        }
        Err(e) => tracing::warn!(error = %e, "could not name the peers that did not answer"),
    }
}

/// One peer's own list, as its `?local=1` reply has it.
pub(crate) struct PeerList {
    pub(crate) daemon_id: String,
    pub(crate) list: AttentionList,
}

/// The own list of each peer of `join`, and the ids of the peers that did
/// not answer with one. An older peer has no such route, and is named too.
pub(crate) async fn read_peer_lists(join: &PeerJoin) -> (Vec<PeerList>, Vec<String>) {
    let mut lists = Vec::new();
    let mut unanswered = Vec::new();
    for (peer, answer) in join.ask(PEER_ATTENTION).await {
        let Some(body) = answer.ok_body() else {
            unanswered.push(peer.daemon_id);
            continue;
        };
        if let Ok(list) = serde_json::from_slice::<AttentionList>(body) {
            lists.push(PeerList {
                daemon_id: peer.daemon_id,
                list,
            });
        } else {
            tracing::warn!(
                daemon_id = %peer.daemon_id,
                "peer returned an invalid attention list"
            );
            unanswered.push(peer.daemon_id);
        }
    }
    (lists, unanswered)
}
