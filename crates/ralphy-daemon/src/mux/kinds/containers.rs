//! The `containers` kind (ADR-0105 D13): what the engines of this machine do
//! while a page shows them. At the `list` level the page gets one
//! `containers.dirty` when the lists of an engine changed, and one
//! `containers.load` per load sample. The `logs` level follows one container.

use std::sync::Arc;

use tokio::sync::mpsc;

use super::{Channel, CloseReason, Opening};
use crate::containers::{Containers, EngineId, Load, News, Subscription};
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
            let subscription = containers.subscribe();
            let out = opening.out;
            Ok(Channel::spawn(move |frames| {
                serve(frames, subscription, out, daemon)
            }))
        }
        Some(Level::Logs) => logs::open(opening, containers),
        None => Err(CloseReason::Refused),
    }
}

async fn serve(
    mut frames: mpsc::Receiver<Vec<u8>>,
    mut subscription: Subscription,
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
            news = subscription.news() => {
                if !sent(&out, daemon.as_deref(), news).await {
                    break;
                }
            }
        }
    }
}

/// Whether the page socket still takes frames after `news` is sent.
async fn sent(out: &ChannelSender, daemon: Option<&str>, news: Vec<News>) -> bool {
    for one in news {
        let sent = match one {
            News::Changed(engine) => {
                send_command_on(out, 0, "containers.dirty", dirty_payload(daemon, &engine)).await
            }
            News::Load(load) => {
                send_command_on(out, 0, "containers.load", load_payload(daemon, &load)).await
            }
        };
        if sent.is_err() {
            return false;
        }
    }
    true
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
