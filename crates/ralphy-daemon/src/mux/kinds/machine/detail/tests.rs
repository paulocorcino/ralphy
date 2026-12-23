//! A local `detail` channel against a machine whose view reads are counted,
//! with paused time.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ralphy_machine::{Known, Reading, Unknown, Uptime};

use super::*;
use crate::machine::{Devices, ReadFn, Warnings};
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
        uptime: Box::new(|| Uptime {
            up_seconds: Err(Unknown::NotSupported),
            processes: Err(Unknown::NotSupported),
            threads: Err(Unknown::NotSupported),
        }),
        disks: Box::new(|| Err(Unknown::NotSupported)),
        network: Box::new(|| Err(Unknown::NotSupported)),
        consoles: Box::new(|_, _| None),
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
