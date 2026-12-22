//! The machine module (ADR-0107 D7, D8): it reads the CPU and the memory of
//! this machine every 5 s for the life of the daemon, with no reader, keeps
//! the latest reading and the 24-hour history, and publishes the latest meter
//! entry to whoever subscribes. A page's meter also reads the peers of the
//! store (`fleet`).

mod fleet;
mod history;
mod wire;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ralphy_machine::{Parts, Reading};
use tokio::sync::watch;

use crate::peer::client::SelfRef;
use crate::sampler::Sampler;
use fleet::Fleet;
use history::{History, Point};
use wire::{memory_percent, LOCAL};

#[cfg(test)]
pub(crate) use fleet::peer_entry;
pub(crate) use fleet::MeterFeed;
pub(crate) use wire::Entry;
#[cfg(test)]
pub(crate) use wire::State;

/// The source of readings: the machine's reader in production, a fake in tests.
pub(crate) type ReadFn = Box<dyn FnMut(Parts) -> Reading + Send>;

const READ_EVERY: Duration = Duration::from_secs(5);

const CPU_AND_MEMORY: Parts = Parts {
    cpu: true,
    memory: true,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MachineMetric {
    Load,
}

#[derive(Default)]
struct Kept {
    latest: Option<Reading>,
    history: History,
}

pub(crate) struct Machine {
    kept: Arc<Mutex<Kept>>,
    meter: watch::Sender<Option<Entry>>,
    /// The peers a page's meter joins; `None` for a machine started with no store.
    fleet: Option<Fleet>,
    _sampler: Arc<Sampler<MachineMetric>>,
}

impl Machine {
    /// Starts the permanent read. Needs a tokio runtime; without one, nothing is read.
    pub(crate) fn start(read: ReadFn) -> Self {
        let kept = Arc::new(Mutex::new(Kept::default()));
        let (meter, _) = watch::channel(None);
        let read = Mutex::new(read);
        let sample = {
            let (kept, meter) = (Arc::clone(&kept), meter.clone());
            move |_due: &BTreeSet<MachineMetric>| {
                let reading = {
                    let mut read = read.lock().unwrap_or_else(PoisonError::into_inner);
                    (*read)(CPU_AND_MEMORY)
                };
                record(&kept, &meter, reading);
            }
        };
        let sampler = Sampler::new(Arc::new(sample));
        sampler.hold_forever(MachineMetric::Load, READ_EVERY);
        Self {
            kept,
            meter,
            fleet: None,
            _sampler: sampler,
        }
    }

    /// Starts the permanent read of this machine. The first reading is taken
    /// now, so a page that opens before the first 5 s tick has an entry at once.
    /// A page's meter joins the peers of `peers_dir`, dialed as `me`.
    pub(crate) fn start_native(peers_dir: PathBuf, me: SelfRef<'_>) -> Arc<Self> {
        let mut reader = ralphy_machine::Reader::new();
        let first = reader.read(CPU_AND_MEMORY);
        let mut machine = Self::start(Box::new(move |parts| reader.read(parts)));
        record(&machine.kept, &machine.meter, first);
        machine.fleet = Some(Fleet::new(peers_dir, me));
        Arc::new(machine)
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the machine `detail` level is its first caller")
    )]
    pub(crate) fn latest(&self) -> Option<Reading> {
        lock(&self.kept).latest.clone()
    }

    /// The latest meter entry, and each new one as it is read.
    pub(crate) fn subscribe(&self) -> watch::Receiver<Option<Entry>> {
        self.meter.subscribe()
    }

    /// What a meter channel reads: this machine only when `own`, else every
    /// daemon of the local fleet.
    pub(crate) fn feed(&self, own: bool) -> MeterFeed {
        let peers = if own {
            None
        } else {
            self.fleet.as_ref().map(Fleet::watch)
        };
        MeterFeed {
            local: self.subscribe(),
            peers,
        }
    }

    /// Reads the history under its lock.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the machine `detail` level is its first caller")
    )]
    pub(crate) fn with_history<R>(&self, read: impl FnOnce(&History) -> R) -> R {
        read(&lock(&self.kept).history)
    }
}

fn record(kept: &Mutex<Kept>, meter: &watch::Sender<Option<Entry>>, reading: Reading) {
    let entry = Entry::from_reading(LOCAL, &reading);
    {
        let mut kept = lock(kept);
        kept.history.push(Point {
            at_ms: reading.at_ms,
            cpu: entry.cpu,
            memory: memory_percent(&reading.memory),
        });
        kept.latest = Some(reading);
    }
    meter.send_replace(Some(entry));
}

fn lock(kept: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
