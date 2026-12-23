//! The `machine` kind (ADR-0107): the CPU and memory of the daemons of the
//! local fleet. The open names a level; at `meter` the page gets the entries
//! known at once, then one `machine.meter` frame each time an entry changes.
//! An open with `own: true`, what a main daemon sends, gets this daemon's
//! entry only, so two daemons that are peers of each other never loop. At
//! `detail` the page gets one daemon's view on screen (`detail`).

mod detail;

use std::sync::Arc;

use tokio::sync::mpsc;

use super::{Channel, CloseReason, Opening};
use crate::machine::{Entry, Machine, MeterFeed};
use crate::mux::ChannelSender;
use crate::routes::send_command_on;

/// How much of the machine a channel gets, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Meter,
    Detail,
}

impl Level {
    fn of(payload: &serde_json::Value) -> Option<Level> {
        match payload.get("level").and_then(serde_json::Value::as_str)? {
            "meter" => Some(Level::Meter),
            "detail" => Some(Level::Detail),
            _ => None,
        }
    }
}

/// Whether the open asks for this daemon's own machine only.
fn own_only(payload: &serde_json::Value) -> bool {
    payload.get("own").and_then(serde_json::Value::as_bool) == Some(true)
}

/// Serve a `machine` channel; an open with no level this kind knows is refused.
// Any socket the `/ws` guard admits may open it; the refusal of a console
// token comes with ADR-0076 (P2 of the resources program).
pub(super) fn open(opening: Opening, machine: &Arc<Machine>) -> Result<Channel, CloseReason> {
    match Level::of(&opening.payload) {
        Some(Level::Meter) => {
            let feed = machine.feed(own_only(&opening.payload));
            let out = opening.out;
            Ok(Channel::spawn(move |frames| serve(frames, feed, out)))
        }
        Some(Level::Detail) => detail::open(opening, machine),
        None => Err(CloseReason::Refused),
    }
}

async fn serve(mut frames: mpsc::Receiver<Vec<u8>>, mut feed: MeterFeed, out: ChannelSender) {
    let mut shown = Vec::new();
    loop {
        let entries = feed.entries();
        if !entries.is_empty() && entries != shown {
            if !sent(&out, &entries).await {
                break;
            }
            shown = entries;
        }
        if !next_change(&mut frames, &mut feed).await {
            break;
        }
    }
}

/// Whether the page socket still takes frames after `entries` are sent.
async fn sent(out: &ChannelSender, entries: &[Entry]) -> bool {
    send_command_on(out, 0, "machine.meter", meter_payload(entries))
        .await
        .is_ok()
}

/// Wait until an entry may have changed. False once the page or the machine is gone.
async fn next_change(frames: &mut mpsc::Receiver<Vec<u8>>, feed: &mut MeterFeed) -> bool {
    loop {
        tokio::select! {
            // A machine channel reads nothing the page sends. The frames are
            // taken so the socket's reader never waits on this channel.
            frame = frames.recv() => {
                if frame.is_none() {
                    return false;
                }
            }
            changed = feed.changed() => return changed,
        }
    }
}

/// The payload of a `machine.meter` frame: the entry of each daemon.
fn meter_payload(entries: &[Entry]) -> serde_json::Value {
    serde_json::json!({ "daemons": entries })
}

#[cfg(test)]
mod tests {
    use ralphy_machine::{Cpu, Memory, Reading};

    use super::*;
    use crate::machine::{peer_entry, State};
    use crate::peer::subscription::PeerState;
    use crate::protocol::Command;
    use crate::tests::golden;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn reading() -> Reading {
        reading_of(37.0, 6, 16)
    }

    /// A reading of `busy` percent CPU and `used` of `total` GiB of memory.
    fn reading_of(busy: f64, used: u64, total: u64) -> Reading {
        Reading {
            at_ms: 1_766_400_000_000,
            cpu: Ok(Cpu {
                busy: Some(busy),
                cores: Vec::new(),
            }),
            memory: Ok(Memory {
                used: used * GIB,
                total: total * GIB,
                commit: Some(((used + 3) * GIB, (total + 8) * GIB)),
                swap: None,
            }),
        }
    }

    #[test]
    fn the_meter_frame_keeps_its_shape() {
        let entry = Entry::from_reading("local", &reading());
        golden::check("machine-meter", meter_payload(&[entry]), &[]);
    }

    /// The fleet frame: this daemon, then a live, a disconnected and an
    /// unsupported peer.
    #[test]
    fn the_fleet_meter_frame_keeps_its_shape() {
        let local = Entry::from_reading("local", &reading());
        let peer_own = Entry::from_reading("local", &reading_of(12.0, 2, 8));
        let peer_frame = Command {
            id: 0,
            verb: "machine.meter".to_owned(),
            payload: meter_payload(&[peer_own]),
        };
        let states = [
            ("01ARZ3NDEKTSV4RRFFQ69G5FB1", PeerState::Live(peer_frame)),
            ("01ARZ3NDEKTSV4RRFFQ69G5FB2", PeerState::Disconnected),
            ("01ARZ3NDEKTSV4RRFFQ69G5FB3", PeerState::Unsupported),
        ];
        let peers = states
            .iter()
            .filter_map(|(daemon, state)| peer_entry(daemon, Some(state)));
        let entries: Vec<Entry> = std::iter::once(local.clone()).chain(peers).collect();
        let states: Vec<State> = entries.iter().map(|entry| entry.state).collect();
        assert_eq!(
            states,
            [
                State::Live,
                State::Live,
                State::Disconnected,
                State::Unsupported
            ]
        );
        golden::check("machine-meter--fleet", meter_payload(&entries), &[]);
    }
}
