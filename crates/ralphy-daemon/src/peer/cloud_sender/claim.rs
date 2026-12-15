//! The cloud claim of a main daemon on its peers (`POST /api/cloud-storage/main`): while this
//! daemon sends its own vaults, it claims each peer of its peers folder every [`EVERY`]. A
//! peer gives the claim to one main daemon at a time, and only for three minutes after the
//! last claim, so a second main daemon takes it over only after the first one stopped.
//!
//! A peer that refuses, does not answer, or is an older version that answers 404 is not
//! watched. None of these is a fault of this daemon, so each is logged at debug only.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ralphy_cloud_storage::CloudStorage;

use crate::peer::{self, PeerDescriptor};

/// How often a main daemon claims its peers. A claim holds three minutes
/// (`main_claim::CLAIM_HOLDS`), so two claims can be lost in a row.
pub(crate) const EVERY: Duration = Duration::from_secs(60);

const CLAIM_PATH: &str = "/api/cloud-storage/main";

/// What the cloud claim of one peer came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Claimed {
    /// The peer gave this daemon the claim.
    Taken,
    /// The peer has no cloud claim route: an older version.
    OldPeer,
    /// The peer answered with another status, or did not answer.
    Refused(String),
}

/// One round: when this daemon sends its vaults by itself, claim each peer of `peers_dir`
/// for the main daemon `daemon_id`. The answer is each peer and what its claim came to;
/// empty when this daemon does not send by itself, so it claims no peer.
pub(crate) async fn claim_round(
    storage: &Arc<dyn CloudStorage>,
    peers_dir: PathBuf,
    daemon_id: &str,
) -> Vec<(PeerDescriptor, Claimed)> {
    let storage = Arc::clone(storage);
    let own = tokio::task::spawn_blocking(move || crate::vault::sends_by_itself(storage.as_ref()));
    if !matches!(own.await, Ok(true)) {
        return Vec::new();
    }
    let (peers, _) = peer::read_peer_store(peers_dir).await;
    let claims = peers.into_iter().map(|peer| async move {
        let claimed = claim_peer(&peer, daemon_id).await;
        (peer, claimed)
    });
    futures_util::future::join_all(claims).await
}

/// Claim `peer` for the main daemon `daemon_id`.
pub(super) async fn claim_peer(peer: &PeerDescriptor, daemon_id: &str) -> Claimed {
    let body = serde_json::json!({ "daemon_id": daemon_id });
    let claimed = match peer::client::post_json(peer, CLAIM_PATH, &body).await {
        Ok((200, _)) => Claimed::Taken,
        Ok((404, _)) => Claimed::OldPeer,
        Ok((status, body)) => {
            Claimed::Refused(format!("HTTP {status} {}", String::from_utf8_lossy(&body)))
        }
        Err(e) => Claimed::Refused(format!("{e:#}")),
    };
    match &claimed {
        Claimed::Taken => {}
        Claimed::OldPeer => {
            tracing::debug!(
                daemon_id = %peer.daemon_id,
                "the peer has no cloud claim route; it is an older version"
            );
        }
        Claimed::Refused(why) => {
            tracing::debug!(
                daemon_id = %peer.daemon_id,
                %why,
                "the peer did not take the cloud claim"
            );
        }
    }
    claimed
}
