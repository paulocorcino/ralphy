//! A local `detail` channel against a machine whose view reads are counted,
//! with paused time.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ralphy_machine::{Known, Reading, Unknown, Uptime};

use super::*;
use crate::machine::{Devices, GpuReader, PortsRead, ReadFn, Warnings};
use crate::mux::Out;

fn unknown_reading() -> Reading {
    Reading {
        at_ms: 0,
        cpu: Err(Unknown::NotSupported),
        memory: Err(Unknown::NotSupported),
    }
}

/// A machine whose view totals count their reads in `reads`.
fn counted_machine(reads: &Arc<AtomicUsize>) -> Arc<Machine> {
    let counted = Arc::clone(reads);
    let devices = Devices {
        totals: Box::new(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            unknown_reading()
        }),
        processor: Box::new(crate::machine::no_processor),
        uptime: Box::new(|| Uptime {
            up_seconds: Err(Unknown::NotSupported),
            processes: Err(Unknown::NotSupported),
            threads: Err(Unknown::NotSupported),
        }),
        disks: Box::new(|| Err(Unknown::NotSupported)),
        network: Box::new(|| Err(Unknown::NotSupported)),
        ports: Box::new(PortsRead::default),
        consoles: Box::new(|_, _| None),
        gpu: GpuReader::none(),
    };
    let read: ReadFn = Box::new(|_| unknown_reading());
    let volumes = Box::new(|| -> Known<ralphy_machine::Volumes> { Err(Unknown::NotSupported) });
    let warnings = Box::leak(Box::new(Warnings::new(|| "box".to_owned())));
    Arc::new(Machine::start_with(read, volumes, devices, warnings))
}

/// A channel on this machine's performance, and the queue of its frames.
fn performance(machine: &Arc<Machine>) -> (Channel, mpsc::Receiver<Out>) {
    let (out, frames_out) = ChannelSender::unread(1_024);
    let machine = Arc::clone(machine);
    let channel = Channel::spawn(move |frames| {
        serve_local(frames, machine, (View::Performance, Sort::Cpu), out)
    });
    (channel, frames_out)
}

async fn sleep_ms(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// The view reads every 1 s; the channel closes half a second after a read,
/// so a hold kept until the close wait ends would read once more.
#[tokio::test(start_paused = true)]
async fn the_view_reads_stop_when_the_channel_closes_or_drops() {
    let reads = Arc::new(AtomicUsize::new(0));
    let machine = counted_machine(&reads);

    let (closed, _queue) = performance(&machine);
    sleep_ms(1_500).await;
    let read = reads.load(Ordering::SeqCst);
    assert!(read >= 1, "the open view reads");
    closed.close();
    sleep_ms(3_000).await;
    assert_eq!(
        reads.load(Ordering::SeqCst),
        read,
        "no read after the close"
    );

    let (dropped, _queue) = performance(&machine);
    sleep_ms(1_500).await;
    let read = reads.load(Ordering::SeqCst);
    drop(dropped);
    sleep_ms(3_000).await;
    assert_eq!(reads.load(Ordering::SeqCst), read, "no read after the drop");
}

#[test]
fn a_peer_that_sends_its_meter_only_shows_the_view_as_unsupported() {
    let meter = protocol::Command {
        id: 0,
        verb: "machine.meter".to_owned(),
        payload: serde_json::json!({ "daemons": [] }),
    };
    let mut relay = Relay::new("peer".to_owned(), View::Performance, Sort::Cpu);
    let frame = relay.frame(Some(&Some(PeerState::MeterOnly(meter))));
    assert_eq!(
        frame,
        Some(serde_json::json!({
            "daemon": "peer", "state": "unsupported", "view": "performance"
        }))
    );
}

/// A peer's live frame whose top view is `top`.
fn peer_top(top: &Value) -> PeerState {
    PeerState::Live(protocol::Command {
        id: 0,
        verb: "machine.meter".to_owned(),
        payload: serde_json::json!({ "daemons": [], "views": { "top": top } }),
    })
}

fn sort_frame(sort: &str) -> PageFrame {
    let command = protocol::Command {
        id: 1,
        verb: "sort".to_owned(),
        payload: serde_json::json!({ "sort": sort }),
    };
    page_frame(&protocol::encode(&Frame::Command(command))).expect("a sort frame")
}

#[test]
fn a_peer_top_frame_carries_the_rows_of_the_page_sort() {
    let live = peer_top(&serde_json::json!({
        "daemon": "local", "state": "live", "view": "top", "at": 5,
        "sorts": { "cpu": [{ "pid": 1 }], "memory": [{ "pid": 2 }], "io": [{ "pid": 3 }] },
        "unknown": {},
    }));
    let mut relay = Relay::new("peer".to_owned(), View::Top, Sort::Cpu);
    let first = relay.frame(Some(&Some(live.clone()))).expect("a frame");
    assert_eq!(first["rows"], serde_json::json!([{ "pid": 1 }]), "{first}");
    assert_eq!(first["daemon"], "peer", "{first}");
    assert!(first.get("sorts").is_none(), "{first}");

    assert!(!relay.take(sort_frame("memory")), "a sort keeps the hold");
    let sorted = relay.frame(Some(&Some(live))).expect("a frame");
    assert_eq!(sorted["sort"], "memory", "{sorted}");
    assert_eq!(
        sorted["rows"],
        serde_json::json!([{ "pid": 2 }]),
        "{sorted}"
    );

    let refused = peer_top(&serde_json::json!({
        "daemon": "local", "state": "live", "view": "top", "at": 5,
        "sorts": null, "unknown": { "sorts": "not_allowed" },
    }));
    let frame = relay.frame(Some(&Some(refused))).expect("a frame");
    assert_eq!(frame["rows"], Value::Null, "{frame}");
    assert_eq!(frame["unknown"]["rows"], "not_allowed", "{frame}");
}

#[test]
fn a_peer_frame_without_the_top_view_keeps_the_page_waiting() {
    let before_top = PeerState::Live(protocol::Command {
        id: 0,
        verb: "machine.meter".to_owned(),
        payload: serde_json::json!({ "daemons": [], "views": { "performance": {} } }),
    });
    let mut relay = Relay::new("peer".to_owned(), View::Top, Sort::Cpu);
    assert_eq!(relay.frame(Some(&Some(before_top))), None);
}
