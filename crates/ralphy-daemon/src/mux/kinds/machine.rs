//! The `machine` kind (ADR-0107): the CPU and memory of this daemon's
//! machine. The open names a level; at `meter` the page gets the latest
//! entry at once, then one `machine.meter` frame per reading.

use std::sync::Arc;

use tokio::sync::{mpsc, watch};

use super::{Channel, CloseReason, Opening};
use crate::machine::{Entry, Machine};
use crate::mux::ChannelSender;
use crate::routes::send_command_on;

/// How much of the machine a channel gets, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Meter,
}

impl Level {
    fn of(payload: &serde_json::Value) -> Option<Level> {
        match payload.get("level").and_then(serde_json::Value::as_str)? {
            "meter" => Some(Level::Meter),
            _ => None,
        }
    }
}

/// Serve a `machine` channel; an open with no level this kind knows is refused.
// Any socket the `/ws` guard admits may open it; the refusal of a console
// token comes with ADR-0076 (P2 of the resources program).
pub(super) fn open(opening: Opening, machine: &Arc<Machine>) -> Result<Channel, CloseReason> {
    match Level::of(&opening.payload) {
        Some(Level::Meter) => {
            let (out, meter) = (opening.out, machine.subscribe());
            Ok(Channel::spawn(move |frames| serve(frames, meter, out)))
        }
        None => Err(CloseReason::Refused),
    }
}

async fn serve(
    mut frames: mpsc::Receiver<Vec<u8>>,
    mut meter: watch::Receiver<Option<Entry>>,
    out: ChannelSender,
) {
    let mut latest = meter.borrow_and_update().clone();
    while sent(&out, latest.take()).await {
        let Some(next) = next_entry(&mut frames, &mut meter).await else {
            break;
        };
        latest = next;
    }
}

/// Whether the page socket still takes frames after `entry`, if any, is sent.
async fn sent(out: &ChannelSender, entry: Option<Entry>) -> bool {
    let Some(entry) = entry else {
        return true;
    };
    send_command_on(out, 0, "machine.meter", meter_payload(&entry))
        .await
        .is_ok()
}

/// The entry after the next change, or `None` once the page or the machine is gone.
async fn next_entry(
    frames: &mut mpsc::Receiver<Vec<u8>>,
    meter: &mut watch::Receiver<Option<Entry>>,
) -> Option<Option<Entry>> {
    loop {
        tokio::select! {
            // A machine channel reads nothing the page sends. The frames are
            // taken so the socket's reader never waits on this channel.
            frame = frames.recv() => {
                frame?;
            }
            changed = meter.changed() => {
                changed.ok()?;
                return Some(meter.borrow_and_update().clone());
            }
        }
    }
}

/// The payload of a `machine.meter` frame: the entry of each daemon.
fn meter_payload(entry: &Entry) -> serde_json::Value {
    serde_json::json!({ "daemons": [entry] })
}

#[cfg(test)]
mod tests {
    use ralphy_machine::{Cpu, Memory, Reading};

    use super::*;
    use crate::tests::golden;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn the_meter_frame_keeps_its_shape() {
        let reading = Reading {
            at_ms: 1_766_400_000_000,
            cpu: Ok(Cpu {
                busy: Some(37.0),
                cores: Vec::new(),
            }),
            memory: Ok(Memory {
                used: 6 * GIB,
                total: 16 * GIB,
                commit: Some((9 * GIB, 24 * GIB)),
                swap: None,
            }),
        };
        let entry = Entry::from_reading("local", &reading);
        golden::check("machine-meter", meter_payload(&entry), &[]);
    }
}
