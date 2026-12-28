//! The log of a container of a peer. Each follow has a channel of its own on the peer: a
//! shared one keeps only its last frame, and would lose lines.

use std::path::PathBuf;

use serde_json::Value;

use super::super::super::{CloseReason, Ctx, Opening};
use super::{send_last, Ask};
use crate::containers::LogEnd;
use crate::mux::{ChannelSender, WriterClosed};
use crate::peer::client::{open_channel, PeerChannel, PeerEvent, SelfRef, SILENCE};
use crate::peer::read_peer_store;
use crate::protocol::{self, Frame};

/// Where the log comes from, and who asks.
pub(super) struct OfPeer {
    peers_dir: PathBuf,
    port: u16,
    own: String,
    daemon: String,
}

impl OfPeer {
    pub(super) fn new(ctx: &Ctx, daemon: String) -> Self {
        Self {
            peers_dir: ctx.host.peers_dir.clone(),
            port: ctx.host.bound_port,
            own: ctx.daemon_id.clone().unwrap_or_default(),
            daemon,
        }
    }

    /// Follows the log until it ends. Dropped, it closes the peer's channel, and the
    /// peer's follow with it.
    pub(super) async fn serve(&self, ask: &Ask, opening: Opening) {
        let end = match self.channel(ask).await {
            Ok(channel) => pass_on(channel, &opening.out).await,
            Err(end) => Ok(end),
        };
        let told = match end {
            Ok(End::Told) => Ok(CloseReason::Done),
            Ok(End::Refused) => Ok(CloseReason::Refused),
            Ok(End::Lost) => send_last(&opening.out, LogEnd::EngineLost)
                .await
                .map(|()| CloseReason::Done),
            Err(gone) => Err(gone),
        };
        if let Ok(reason) = told {
            opening.end(reason).await;
        }
    }

    async fn channel(&self, ask: &Ask) -> Result<PeerChannel, End> {
        let (peers, _rejected) = read_peer_store(self.peers_dir.clone()).await;
        let peer = peers.iter().find(|peer| peer.daemon_id == self.daemon);
        let peer = peer.ok_or(End::Refused)?;
        let me = SelfRef {
            port: self.port,
            daemon_id: &self.own,
        };
        let channel = open_channel(peer, me, "containers", fields(ask)).await;
        channel.map_err(|error| {
            tracing::debug!(?error, peer = self.daemon, "a log of a peer did not open");
            End::Lost
        })
    }
}

/// What the peer is asked: the log of a container of its own.
fn fields(ask: &Ask) -> Value {
    serde_json::json!({
        "level": "logs",
        "engine": ask.engine.as_str(),
        "id": ask.id.as_str(),
        "timestamps": ask.timestamps,
        "tail": ask.tail,
    })
}

/// How the follow on the peer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The page has the last frame, with its reason.
    Told,
    Refused,
    /// The peer does not answer, or its link dropped.
    Lost,
}

/// Passes each frame on. The next one is read after the page got the last one, so a page
/// that reads slowly slows the peer, and no line is dropped.
async fn pass_on(mut channel: PeerChannel, out: &ChannelSender) -> Result<End, WriterClosed> {
    loop {
        match channel.next_within(SILENCE).await {
            PeerEvent::Frame(frame) => {
                let is_last = is_last(&frame);
                out.send(frame).await?;
                out.sent().await?;
                if is_last {
                    return Ok(End::Told);
                }
            }
            PeerEvent::Closed { reason } if reason == CloseReason::Refused.as_wire() => {
                return Ok(End::Refused);
            }
            PeerEvent::Closed { .. } | PeerEvent::Gone => return Ok(End::Lost),
        }
    }
}

fn is_last(frame: &[u8]) -> bool {
    let Ok(Frame::Command(command)) = protocol::decode(frame) else {
        return false;
    };
    command.verb == "containers.log.end"
}
