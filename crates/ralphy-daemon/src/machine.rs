//! The machine module (ADR-0107 D7, D8, D12): it reads the CPU and the memory of
//! this machine every 5 s and its local disks every 60 s for the life of the
//! daemon, with no reader, keeps the latest reading and the 24-hour history,
//! publishes the latest meter entry to whoever subscribes, and feeds the warnings.
//! A page's meter also reads the peers of the store (`fleet`). A `detail` view
//! holds the disks, the network and a second CPU and memory read while it lives;
//! the `top` view holds the process table, and the `ports` view the listening sockets.

mod belongs;
mod devices;
mod fleet;
mod gpu;
mod history;
mod ports;
mod top;
mod views;
mod warnings;
mod wire;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use ralphy_machine::{
    Disk, Interface, Known, MemoryInputs, Parts, Processor, Reading, Uptime, Volumes,
};
use tokio::sync::watch;

use crate::peer::client::SelfRef;
use crate::peer::subscription::SubscriptionHold;
use crate::sampler::{SampleFn, Sampler};
use crate::session::SessionManager;
use fleet::Fleet;
use history::{History, Point};
use views::{DetailReads, ViewsHeld};
use wire::{memory_percent, LOCAL};

#[cfg(test)]
pub(crate) use fleet::peer_entry;
pub(crate) use fleet::MeterFeed;
pub(crate) use gpu::GpuReader;
use ports::PortsFn;
#[cfg(test)]
pub(crate) use ports::PortsRead;
pub(crate) use top::Sorted;
use top::{ConsoleOf, TopReads};
pub(crate) use views::{DetailFeed, View};
pub(crate) use warnings::{Warnings, WARNINGS};
pub(crate) use wire::Entry;
#[cfg(test)]
pub(crate) use wire::State;

/// The source of readings: the machine's reader in production, a fake in tests.
pub(crate) type ReadFn = Box<dyn FnMut(Parts) -> Reading + Send>;

/// The source of the local fixed volumes: the machine's list in production, a fake in tests.
pub(crate) type DisksFn = Box<dyn FnMut() -> Known<Volumes> + Send>;

/// The reads only a `detail` view holds: the machine's readers in production, fakes in tests.
pub(crate) struct Devices {
    /// CPU and memory for a view, on a reader of its own, so the 5 s read keeps its span.
    pub(crate) totals: ReadFn,
    pub(crate) uptime: Box<dyn FnMut() -> Uptime + Send>,
    /// The CPU's name and cores; read once each time a view opens.
    pub(crate) processor: Box<dyn Fn() -> Processor + Send>,
    pub(crate) disks: Box<dyn FnMut() -> Known<Vec<Disk>> + Send>,
    pub(crate) network: Box<dyn FnMut() -> Known<Vec<Interface>> + Send>,
    pub(crate) ports: PortsFn,
    /// The console that holds a process of the top view or a socket of the ports view.
    pub(crate) consoles: ConsoleOf,
    /// The GPUs, for the views that show them.
    pub(crate) gpu: GpuReader,
}

impl Devices {
    fn native(consoles: ConsoleOf) -> Self {
        let mut totals = ralphy_machine::Reader::new();
        let mut disks = ralphy_machine::Disks::new();
        let mut network = ralphy_machine::Network::new();
        Self {
            totals: Box::new(move |parts| totals.read(parts)),
            uptime: Box::new(ralphy_machine::uptime::read),
            processor: Box::new(ralphy_machine::processor::read),
            disks: Box::new(move || disks.read()),
            network: Box::new(move || network.read()),
            ports: Box::new(ports::native),
            consoles,
            gpu: GpuReader::native(),
        }
    }
}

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
    /// CPU, memory and the up time, for a view.
    Totals,
    Disks,
    Network,
    /// The GPUs; the Top rows carry the share of the read started a tick before.
    Gpu,
    /// The process table, for the top view.
    Processes,
    /// The listening sockets, for the ports view.
    Ports,
}

impl MachineMetric {
    /// Whether only a `detail` view reads it.
    fn is_detail(self) -> bool {
        match self {
            MachineMetric::Load | MachineMetric::Volumes => false,
            MachineMetric::Totals
            | MachineMetric::Disks
            | MachineMetric::Network
            | MachineMetric::Gpu
            | MachineMetric::Processes
            | MachineMetric::Ports => true,
        }
    }
}

/// Where the readings come from.
struct Sources {
    read: ReadFn,
    disks: DisksFn,
    devices: Devices,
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
            MachineMetric::Volumes => {
                let volumes = (self.disks)();
                match &volumes {
                    Ok(volumes) => warnings.disks(now_ms(), volumes),
                    Err(why) => warnings.disks_unread(*why),
                }
                lock(kept).volumes = Some(volumes);
            }
            MachineMetric::Totals => {
                let reading = (self.devices.totals)(CPU_AND_MEMORY);
                let uptime = (self.devices.uptime)();
                self.name_processor(kept);
                let mut kept = lock(kept);
                kept.detail.totals = Some(reading);
                kept.detail.uptime = Some(uptime);
            }
            MachineMetric::Disks => {
                let disks = (self.devices.disks)();
                lock(kept).detail.disks = Some(disks);
            }
            MachineMetric::Network => {
                let network = (self.devices.network)();
                lock(kept).detail.network = Some(network);
            }
            MachineMetric::Gpu => {
                if let Some(gpu) = self.devices.gpu.read() {
                    lock(kept).detail.gpu = Some(gpu);
                }
            }
            MachineMetric::Processes => {
                let (previous, start) = lock(kept).start_top_read();
                let top = top::read(previous.as_ref(), &self.devices.consoles);
                lock(kept).end_top_read(start, top);
            }
            MachineMetric::Ports => {
                let (previous, start) = lock(kept).start_ports_read();
                let read = (self.devices.ports)();
                let rows = ports::reads(&read, previous.as_ref(), &self.devices.consoles);
                lock(kept).end_read(View::Ports, start, |detail| detail.ports = Some(rows));
            }
        }
    }
}

impl Sources {
    /// Reads what the CPU is, once per open view, with no lock held over the read.
    fn name_processor(&self, kept: &Mutex<Kept>) {
        let known = lock(kept).detail.processor.is_some();
        if !known {
            let processor = (self.devices.processor)();
            lock(kept).detail.processor = Some(processor);
        }
    }
}

#[derive(Default)]
struct Kept {
    latest: Option<Reading>,
    history: History,
    /// The local fixed volumes of the last 60 s read.
    volumes: Option<Known<Volumes>>,
    detail: DetailReads,
    /// Counts each change of the reads of a view of [`View::COUNTED`]: a
    /// read kept, or the reads forgotten.
    changes: BTreeMap<View, u64>,
}

impl Kept {
    /// The count of the changes of `view`'s reads.
    fn changes(&self, view: View) -> u64 {
        self.changes.get(&view).copied().unwrap_or(0)
    }

    fn count_change(&mut self, view: View) {
        let count = self.changes.entry(view).or_insert(0);
        *count = count.wrapping_add(1);
    }

    /// The table the next top read is ranked against, and the count it starts at.
    fn start_top_read(&mut self) -> (Option<top::Table>, u64) {
        (self.detail.top.table.take(), self.changes(View::Top))
    }

    /// The table the next ports read makes its rates from, and the count it starts at.
    fn start_ports_read(&self) -> (Option<top::Table>, u64) {
        let table = self.detail.ports.as_ref().map(|ports| ports.table.clone());
        (table, self.changes(View::Ports))
    }

    fn end_top_read(&mut self, start: u64, top: TopReads) {
        self.end_read(View::Top, start, |detail| detail.top = top);
    }

    /// Keep what `keep` writes of `view`, read since the count `start`, unless
    /// the reads were forgotten while it was read.
    fn end_read(&mut self, view: View, start: u64, keep: impl FnOnce(&mut DetailReads)) {
        if self.changes(view) == start {
            keep(&mut self.detail);
            self.count_change(view);
        }
    }

    /// Forget what `view` read: no view of it is held.
    fn forget(&mut self, view: View) {
        match view {
            View::Top => self.detail.top = TopReads::default(),
            View::Ports => self.detail.ports = None,
            View::Summary | View::Performance => return,
        }
        self.count_change(view);
    }

    /// Forget what every view read: no view is held.
    fn forget_reads(&mut self) {
        self.detail = DetailReads::default();
        for view in View::COUNTED {
            self.count_change(view);
        }
    }
}

pub(crate) struct Machine {
    kept: Arc<Mutex<Kept>>,
    meter: watch::Sender<Option<Entry>>,
    /// Counts the reads of a view's metrics.
    detail_read: watch::Sender<u64>,
    views_held: Arc<ViewsHeld>,
    /// The peers a page's meter joins; `None` for a machine started with no store.
    fleet: Option<Fleet>,
    sampler: Arc<Sampler<MachineMetric>>,
    /// The sampler's read, for a read outside its intervals.
    sample: SampleFn<MachineMetric>,
}

impl Machine {
    /// [`Machine::start_with`] a machine with no disk and no network.
    #[cfg(test)]
    pub(crate) fn start(read: ReadFn, disks: DisksFn, warnings: &'static Warnings) -> Self {
        let devices = Devices {
            totals: Box::new(|_| Reading {
                at_ms: 0,
                cpu: Err(ralphy_machine::Unknown::NotSupported),
                memory: Err(ralphy_machine::Unknown::NotSupported),
            }),
            uptime: Box::new(|| Uptime {
                up_seconds: Err(ralphy_machine::Unknown::NotSupported),
                processes: Err(ralphy_machine::Unknown::NotSupported),
                threads: Err(ralphy_machine::Unknown::NotSupported),
            }),
            processor: Box::new(no_processor),
            disks: Box::new(|| Err(ralphy_machine::Unknown::NotSupported)),
            network: Box::new(|| Err(ralphy_machine::Unknown::NotSupported)),
            ports: Box::new(PortsRead::default),
            consoles: Box::new(|_, _| None),
            gpu: GpuReader::none(),
        };
        Self::start_with(read, disks, devices, warnings)
    }

    /// Starts the permanent reads: CPU and memory every 5 s, the local disks now and
    /// every 60 s, each fed to `warnings`; `devices` are read only while a view holds them.
    /// Needs a tokio runtime; without one, nothing is read.
    pub(crate) fn start_with(
        read: ReadFn,
        disks: DisksFn,
        devices: Devices,
        warnings: &'static Warnings,
    ) -> Self {
        let kept = Arc::new(Mutex::new(Kept::default()));
        let (meter, _) = watch::channel(None);
        let (detail_read, _) = watch::channel(0_u64);
        let sources = Mutex::new(Sources {
            read,
            disks,
            devices,
        });
        let sample = {
            let (kept, meter, detail_read) =
                (Arc::clone(&kept), meter.clone(), detail_read.clone());
            move |due: &BTreeSet<MachineMetric>| {
                let mut sources = sources.lock().unwrap_or_else(PoisonError::into_inner);
                for metric in due {
                    sources.sample(*metric, &kept, &meter, warnings);
                }
                if due.iter().any(|metric| metric.is_detail()) {
                    lock(&kept).detail.at_ms = Some(now_ms());
                    detail_read.send_modify(|reads| *reads = reads.wrapping_add(1));
                }
            }
        };
        let sample: SampleFn<MachineMetric> = Arc::new(sample);
        let sampler = Sampler::new(Arc::clone(&sample));
        sampler.hold_forever(MachineMetric::Load, READ_EVERY);
        sampler.hold_forever(MachineMetric::Volumes, CHECK_DISKS_EVERY);
        sampler.read_now(MachineMetric::Volumes);
        Self {
            kept,
            meter,
            detail_read,
            views_held: Arc::default(),
            fleet: None,
            sampler,
            sample,
        }
    }

    /// Starts the permanent read of this machine. The first reading is taken
    /// now, so a page that opens before the first 5 s tick has an entry at once.
    /// A page's meter joins the peers of `peers_dir`, dialed as `me`; the top
    /// view asks the process registry of `sessions` which console holds a process.
    pub(crate) fn start_native(
        peers_dir: PathBuf,
        me: SelfRef<'_>,
        sessions: Weak<SessionManager>,
    ) -> Arc<Self> {
        let mut reader = ralphy_machine::Reader::new();
        let first = reader.read(CPU_AND_MEMORY);
        let read = Box::new(move |parts| reader.read(parts));
        let volumes = Box::new(ralphy_machine::volumes::local);
        let mut machine = Self::start_with(
            read,
            volumes,
            Devices::native(top::consoles_of(sessions)),
            &WARNINGS,
        );
        record(&machine.kept, &machine.meter, first);
        machine.fleet = Some(Fleet::new(peers_dir, me));
        Arc::new(machine)
    }

    #[cfg(test)]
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
    #[cfg(test)]
    pub(crate) fn with_history<R>(&self, read: impl FnOnce(&History) -> R) -> R {
        read(&lock(&self.kept).history)
    }

    /// What a `detail` reader of `views` on this machine reads.
    pub(crate) fn detail(self: &Arc<Self>, views: BTreeSet<View>) -> DetailFeed {
        DetailFeed::new(Arc::clone(self), views)
    }

    /// Holds `view` on the shared subscription of the peer `daemon`; `None`
    /// when the store does not name it.
    pub(crate) async fn hold_peer(&self, daemon: &str, view: View) -> Option<SubscriptionHold> {
        self.fleet
            .as_ref()?
            .hold_peer(daemon, view.peer_payload())
            .await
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

/// A CPU the system tells nothing about, for a test that does not read it.
#[cfg(test)]
pub(crate) fn no_processor() -> Processor {
    Processor {
        name: Err(ralphy_machine::Unknown::NotSupported),
        cores: Err(ralphy_machine::Unknown::NotSupported),
        logical: Err(ralphy_machine::Unknown::NotSupported),
    }
}

/// Now, in milliseconds since the Unix epoch.
fn now_ms() -> u64 {
    u64::try_from(jiff::Timestamp::now().as_millisecond()).unwrap_or(0)
}

fn lock(kept: &Mutex<Kept>) -> MutexGuard<'_, Kept> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod belongs_tests;
#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod tests;
