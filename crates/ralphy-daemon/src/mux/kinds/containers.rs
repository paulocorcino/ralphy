//! The `containers` kind (ADR-0105 D13): what the engines of this machine do
//! while a page shows them. At the `list` level the page gets one
//! `containers.dirty` when the lists of an engine changed, and one
//! `containers.load` per load sample, for each daemon of the local fleet. An open
//! with `own: true`, what a main daemon sends, gets this daemon only, so two
//! daemons that are peers of each other never loop. The `logs` level follows one
//! container.

use std::sync::Arc;

use tokio::sync::mpsc;

use super::{Channel, CloseReason, Opening};
use crate::containers::{Containers, EngineId, Load, News, PageFeed, PeerNews, Told};
use crate::mux::ChannelSender;
use crate::routes::send_command_on;

mod logs;

/// What a channel follows, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    List,
    Logs,
}

impl Level {
    fn of(payload: &serde_json::Value) -> Option<Level> {
        match payload.get("level").and_then(serde_json::Value::as_str)? {
            "list" => Some(Level::List),
            "logs" => Some(Level::Logs),
            _ => None,
        }
    }
}

/// Serve a `containers` channel; an open with no level this kind knows is refused.
// The refusal of a console token (ADR-0105 D12) comes with ADR-0076, as in `machine`.
pub(super) fn open(
    opening: Opening,
    containers: &Arc<Containers>,
    daemon: Option<String>,
) -> Result<Channel, CloseReason> {
    match Level::of(&opening.payload) {
        Some(Level::List) => {
            let own = super::own_only(&opening.payload);
            let feed = containers.feed(own);
            let out = opening.out;
            Ok(Channel::spawn(async move |frames| {
                // The main daemon hears that the channel is open, and reads what
                // changed while it was not.
                let connected = Told::Own(vec![News::Changed(None)]);
                if !own || sent(&out, daemon.as_deref(), connected).await {
                    serve(frames, feed, out, daemon).await;
                }
            }))
        }
        Some(Level::Logs) => logs::open(opening, containers),
        None => Err(CloseReason::Refused),
    }
}

async fn serve(
    mut frames: mpsc::Receiver<Vec<u8>>,
    mut feed: PageFeed,
    out: ChannelSender,
    daemon: Option<String>,
) {
    loop {
        tokio::select! {
            // A containers channel reads nothing the page sends. The frames are
            // taken so the socket's reader never waits on this channel.
            frame = frames.recv() => if frame.is_none() {
                break;
            },
            news = feed.news() => {
                if !sent(&out, daemon.as_deref(), news).await {
                    break;
                }
            }
        }
    }
}

/// Whether the page socket still takes frames after `told` is sent.
async fn sent(out: &ChannelSender, own: Option<&str>, told: Told) -> bool {
    let frames: Vec<Payload> = match told {
        Told::Own(news) => news.iter().map(|news| own_payload(own, news)).collect(),
        Told::Peers(news) => news.into_iter().map(peer_payload).collect(),
    };
    for frame in frames {
        let sent = match frame {
            Payload::Dirty(dirty) => send_command_on(out, 0, "containers.dirty", dirty).await,
            Payload::Load(load) => send_command_on(out, 0, "containers.load", load).await,
        };
        if sent.is_err() {
            return false;
        }
    }
    true
}

enum Payload {
    Dirty(serde_json::Value),
    Load(serde_json::Value),
}

fn own_payload(daemon: Option<&str>, news: &News) -> Payload {
    match news {
        News::Changed(engine) => Payload::Dirty(dirty_payload(daemon, engine)),
        News::Load(load) => Payload::Load(load_payload(daemon, load)),
    }
}

/// The frame of a peer, under the ID that this daemon knows it by.
fn peer_payload((daemon, news): (String, PeerNews)) -> Payload {
    match news {
        PeerNews::Changed(engine) => Payload::Dirty(dirty_payload(Some(&daemon), &engine)),
        PeerNews::Load(mut load) => {
            if let Some(fields) = load.as_object_mut() {
                fields.insert("daemon".to_owned(), daemon.into());
            }
            Payload::Load(load)
        }
    }
}

fn dirty_payload(daemon: Option<&str>, engine: &EngineId) -> serde_json::Value {
    serde_json::json!({ "daemon": daemon, "engine": engine })
}

fn load_payload(daemon: Option<&str>, load: &Load) -> serde_json::Value {
    serde_json::json!({ "daemon": daemon, "at_ms": load.at_ms, "engines": load.engines })
}

#[cfg(test)]
mod tests {
    use ralphy_containers::ContainerLoad;

    use super::*;
    use crate::containers::EngineLoad;
    use crate::tests::golden;

    const DAEMON: Option<&str> = Some("01ARZ3NDEKTSV4RRFFQ69G5FAV");
    const ENGINE: &str = "11111111-2222-4333-8444-555555555555";

    #[test]
    fn the_dirty_frame_keeps_its_shape() {
        let engine = Some(ENGINE.to_owned());
        golden::check("containers-dirty", dirty_payload(DAEMON, &engine), &[]);
    }

    /// The first container has one sample, and the second has two.
    #[test]
    fn the_load_frame_keeps_its_shape() {
        let first = ContainerLoad {
            id: "c".repeat(64),
            memory: Some(4_456_448),
            ..ContainerLoad::default()
        };
        let second = ContainerLoad {
            id: "a".repeat(64),
            cpu: Some(150.0),
            memory: Some(67_108_864),
            memory_limit: Some(16_729_772_032),
            net_in: Some(2_000),
            net_out: Some(1_000),
            disk_read: Some(5_120),
            disk_write: Some(8_192),
            pids: Some(7),
        };
        let load = Load {
            at_ms: 1_797_721_066_116,
            engines: vec![EngineLoad {
                id: Some(ENGINE.to_owned()),
                containers: vec![first, second],
            }],
        };
        golden::check("containers-load", load_payload(DAEMON, &load), &[]);
    }
}
