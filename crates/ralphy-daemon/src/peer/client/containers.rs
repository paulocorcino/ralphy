//! The reads of a peer's containers (ADR-0105 D9).

use std::time::Duration;

use anyhow::Result;

use super::{send, Bounds, Content};
use crate::peer::PeerDescriptor;

/// The header that a relay adds for a page: the device that asked, or `unknown`.
/// A peer gives the text of an engine only with it (ADR-0105 D17).
pub(crate) const RELAYED_DEVICE: &str = "x-ralphy-relayed-device";

/// How long a peer has to answer. Longer than [`super::PEER_TIMEOUT`]: the peer can
/// search for its engines for 3 s, and then wait 10 s for one of them. The page
/// waits 20 s.
const PEER_CONTAINERS_TIMEOUT: Duration = Duration::from_secs(15);

/// `GET <path>` from `d`, for a page of the device `device`.
pub(crate) async fn get_containers(
    d: &PeerDescriptor,
    path: &str,
    device: &str,
) -> Result<(u16, Vec<u8>)> {
    let content = Content {
        json: None,
        extra: &[(RELAYED_DEVICE, device)],
    };
    let bounds = Bounds::timeout(PEER_CONTAINERS_TIMEOUT);
    send(d, "GET", path, Some(content), bounds).await
}
