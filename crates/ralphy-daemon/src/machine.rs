//! The machine module (ADR-0107 D7, D8, D12): it reads the CPU and the memory of
//! this machine every 5 s and its local disks every 60 s for the life of the
//! daemon, with no reader, keeps the latest reading and the 24-hour history,
//! publishes the latest meter entry to whoever subscribes, and feeds the warnings.
//! A page's meter also reads the peers of the store (`fleet`).

mod fleet;
mod history;
mod warnings;
mod wire;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ralphy_machine::{Known, MemoryInputs, Parts, Reading, Volumes};
use tokio::sync::watch;

use crate::peer::client::SelfRef;
use crate::sampler::Sampler;
use fleet::Fleet;
use history::{History, Point};
use wire::{memory_percent, LOCAL};

#[cfg(test)]
pub(crate) use fleet::peer_entry;
pub(crate) use fleet::MeterFeed;
pub(crate) use warnings::{Warnings, WARNINGS};
pub(crate) use wire::Entry;
#[cfg(test)]
pub(crate) use wire::State;

/// The source of readings: the machine's reader in production, a fake in tests.
pub(crate) type ReadFn = Box<dyn FnMut(Parts) -> Reading + Send>;

/// The source of the local fixed volumes: the machine's list in production, a fake in tests.
pub(crate) type DisksFn = Box<dyn FnMut() -> Known<Volumes> + Send>;

const READ_EVERY: Duration = Duration::from_secs(5);
const CHECK_DISKS_EVERY: Duration = Duration::from_secs(60);

const CPU_AND_MEMORY: Parts = Parts {
    cpu: true,
    memory: true,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MachineMetric {
    Load,
    Volumes,
}

/// Where the readings come from.
struct Sources {
    read: ReadFn,
    disks: DisksFn,
}

impl Sources {
    fn sample(
        &mut self,
        metric: MachineMetric,
        kept: &Mutex<Kept>,
        meter: &watch::Sender<Option<Entry>>,
        warnings: &Warnings,
    ) {
        match metric {
            MachineMetric::Load => {
                let reading = (self.read)(CPU_AND_MEMORY);
                let inputs = reading.memory.as_ref().ok().map(|m| MemoryInputs::read(*m));
                warnings.memory(reading.at_ms, inputs);
                record(kept, meter, reading);
            }
            MachineMetric::Volumes => match (self.disks)() {
                Ok(volumes) => warnings.disks(now_ms(), &volumes),
                Err(why) => warnings.disks_unread(why),
            },
        }
    }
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
    /// Starts the permanent reads: CPU and memory every 5 s, the local disks every 60 s,
    /// each fed to `warnings`. Needs a tokio runtime; without one, nothing is read.
    pub(crate) fn start(read: ReadFn, disks: DisksFn, warnings: &'static Warnings) -> Self {
        let kept = Arc::new(Mutex::new(Kept::default()));
        let (meter, _) = watch::channel(None);
        let sources = Mutex::new(Sources { read, disks });
        let sample = {
            let (kept, meter) = (Arc::clone(&kept), meter.clone());
            move |due: &BTreeSet<MachineMetric>| {
                let mut sources = sources.lock().unwrap_or_else(PoisonError::into_inner);
                for metric in due {
                    sources.sample(*metric, &kept, &meter, warnings);
                }
            }
        };
        let sampler = Sampler::new(Arc::new(sample));
        sampler.hold_forever(MachineMetric::Load, READ_EVERY);
        sampler.hold_forever(MachineMetric::Volumes, CHECK_DISKS_EVERY);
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
        let read = Box::new(move |parts| reader.read(parts));
        let mut machine = Self::start(read, Box::new(ralphy_machine::volumes::local), &WARNINGS);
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

/// Now, in milliseconds since the Unix epoch.
fn now_ms() -> u64 {
    u64::try_from(jiff::Timestamp::now().as_millisecond()).unwrap_or(0)
}

fn lock(kept: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
