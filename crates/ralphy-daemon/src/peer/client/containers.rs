//! The containers of a peer: their reads, and an operation on one (ADR-0105 D9, D11).

use std::time::Duration;

use anyhow::Result;
use serde_json::Value;
use tokio::time::Instant;

use super::{probe, send, transport_failed, Bounds, Content, PeerStatus, SelfRef};
use crate::device::DeviceId;
use crate::peer::PeerDescriptor;
use crate::protocol::Command;

/// The header that a relay adds for a page: the device that asked, or `unknown`.
/// A peer gives the text of an engine only with it (ADR-0105 D17).
pub(crate) const RELAYED_DEVICE: &str = "x-ralphy-relayed-device";
/// The header beside it: the ID of the daemon that relays (ADR-0105 D11).
pub(crate) const RELAYED_BY: &str = "x-ralphy-relayed-by";

/// `GET <path>` from `d` until `until`, for a page of the device `device`.
pub(crate) async fn get_containers(
    d: &PeerDescriptor,
    path: &str,
    device: &str,
    until: Instant,
) -> Result<(u16, Vec<u8>)> {
    let content = Content {
        json: None,
        extra: &[(RELAYED_DEVICE, device)],
    };
    let bounds = Bounds::timeout(until.saturating_duration_since(Instant::now()));
    send(d, "GET", path, Some(content), bounds).await
}

/// How long the relay of an operation takes at most. An operation takes up to 50 s on
/// its daemon, and the page waits 60 s.
const PEER_OPERATION_TIMEOUT: Duration = Duration::from_secs(55);

/// The page that a relay asks for.
#[derive(Debug)]
pub(crate) struct ForPage {
    device: String,
    by: String,
}

impl ForPage {
    /// The page of `device`, which the daemon `by` serves.
    pub(crate) fn new(device: Option<DeviceId>, by: &str) -> Self {
        let device = device.map_or_else(|| "unknown".to_owned(), |device| device.to_string());
        let by = by.to_owned();
        Self { device, by }
    }

    pub(crate) fn headers(&self) -> [(&'static str, &str); 2] {
        [(RELAYED_DEVICE, &self.device), (RELAYED_BY, &self.by)]
    }
}

/// Why an operation has no reply of its peer.
#[derive(Debug)]
pub(crate) enum NoReply {
    /// The peer did nothing, with what a person reads about it.
    NotSent(String),
    /// The peer can have got the operation, and can still do it.
    Unknown,
}

/// Whether no connection was made, so that no byte of the request left. Every other
/// failure can come after the request.
fn has_no_connection(error: &anyhow::Error) -> bool {
    let error = error.downcast_ref::<hyper_util::client::legacy::Error>();
    error.is_some_and(hyper_util::client::legacy::Error::is_connect)
}

/// The reply of `d` to the Engine verb `command`, which is sent at most once.
pub(crate) async fn operate(
    d: &PeerDescriptor,
    me: SelfRef<'_>,
    command: &Command,
    page: &ForPage,
) -> Result<Value, NoReply> {
    let until = Instant::now() + PEER_OPERATION_TIMEOUT;
    let status = probe(d, me).await;
    if status != PeerStatus::Reachable {
        return Err(NoReply::NotSent(status.diagnosis(&d.environment)));
    }
    let body = serde_json::json!(command);
    let content = Content {
        json: Some(&body),
        extra: &page.headers(),
    };
    let bounds = Bounds::timeout(until.saturating_duration_since(Instant::now()));
    let sent = send(d, "POST", "/api/peer/command", Some(content), bounds);
    let why = match sent.await {
        Ok((200, body)) => match serde_json::from_slice(&body) {
            Ok(reply) => return Ok(reply),
            Err(error) => format!("the reply does not read: {error}"),
        },
        Ok((status @ 400..=499, _)) => {
            let why = format!("{} refused it with HTTP {status}.", d.environment);
            return Err(NoReply::NotSent(why));
        }
        Ok((status, _)) => format!("the peer answered HTTP {status}"),
        Err(error) if has_no_connection(&error) => {
            let why = transport_failed(d, format!("{error:#}")).await;
            return Err(NoReply::NotSent(why));
        }
        Err(error) => format!("{error:#}"),
    };
    tracing::warn!(peer = %d.daemon_id, why, "the result of a relayed operation is unknown");
    Err(NoReply::Unknown)
}
