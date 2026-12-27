//! The views of the `detail` level (ADR-0107 D7, D8, D10): each view on
//! screen holds its metrics on the machine's sampler while it lives, and its
//! frame names a `null` value's reason in the `unknown` of the same object.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ralphy_machine::{
    Cpu, Disk, Interface, InterfaceFacts, Known, Processor, Reading, Uptime, Volumes,
};
use serde_json::{json, Map, Value};
use tokio::sync::watch;

use super::gpu::{self, GpuReads};
use super::history::History;
use super::ports::{self, PortsReads};
use super::top::{self, Sorted, TopReads};
use super::wire::{reason, Entry, LOCAL};
use super::{lock, Kept, Machine, MachineMetric};
use crate::sampler::Hold;

/// The reason word of a speed or a share that needs a second reading.
pub(super) const FIRST_READING: &str = "first_reading";

/// A view of the `detail` level, a closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum View {
    /// The load summary: disks and network every 5 s.
    Summary,
    /// Performance: CPU, memory, disks and network every 1 s, and the history.
    Performance,
    /// Top consumers: the heaviest processes every 5 s.
    Top,
    /// The listening sockets: once at the open, then every 10 s.
    Ports,
}

impl View {
    /// The views whose reads are forgotten when their last view drops, and
    /// whose frame goes only when their reads changed.
    pub(super) const COUNTED: [View; 2] = [View::Top, View::Ports];

    pub(crate) fn named(name: &str) -> Option<View> {
        match name {
            "summary" => Some(View::Summary),
            "performance" => Some(View::Performance),
            "top" => Some(View::Top),
            "ports" => Some(View::Ports),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            View::Summary => "summary",
            View::Performance => "performance",
            View::Top => "top",
            View::Ports => "ports",
        }
    }

    /// The metrics this view reads, and how often.
    fn holds(self) -> &'static [(MachineMetric, Duration)] {
        const SECOND: Duration = Duration::from_secs(1);
        const FIVE: Duration = Duration::from_secs(5);
        const TEN: Duration = Duration::from_secs(10);
        match self {
            View::Summary => &[
                (MachineMetric::Disks, FIVE),
                (MachineMetric::Network, FIVE),
                (MachineMetric::Gpu, FIVE),
            ],
            View::Performance => &[
                (MachineMetric::Totals, SECOND),
                (MachineMetric::Disks, SECOND),
                (MachineMetric::Network, SECOND),
                (MachineMetric::Gpu, SECOND),
            ],
            View::Top => &[(MachineMetric::Gpu, FIVE), (MachineMetric::Processes, FIVE)],
            View::Ports => &[(MachineMetric::Ports, TEN)],
        }
    }

    /// The open payload a hold of this view asks a peer for.
    pub(crate) fn peer_payload(self) -> Value {
        json!({ "level": "detail", "views": [self.name()] })
    }
}

/// What the views read, kept while at least one view is held.
#[derive(Debug, Clone, Default)]
pub(super) struct DetailReads {
    /// When a view's metric was last read.
    pub(super) at_ms: Option<u64>,
    pub(super) totals: Option<Reading>,
    pub(super) uptime: Option<Uptime>,
    pub(super) processor: Option<Processor>,
    pub(super) disks: Option<Known<Vec<Disk>>>,
    pub(super) network: Option<Known<Vec<Interface>>>,
    pub(super) top: TopReads,
    pub(super) gpu: Option<GpuReads>,
    pub(super) ports: Option<PortsReads>,
}

/// How many views are held, and how many of them are each view of
/// [`View::COUNTED`]; the reads are forgotten when the last one drops, so a
/// view that opens later never shows a value read long before.
#[derive(Default)]
pub(super) struct ViewsHeld {
    all: AtomicUsize,
    top: AtomicUsize,
    ports: AtomicUsize,
}

impl ViewsHeld {
    /// The count of the views of `view`, when it is counted on its own.
    fn of(&self, view: View) -> Option<&AtomicUsize> {
        match view {
            View::Top => Some(&self.top),
            View::Ports => Some(&self.ports),
            View::Summary | View::Performance => None,
        }
    }
}

/// One view's metrics, read while it lives.
struct ViewHold {
    view: View,
    _holds: Vec<Hold<MachineMetric>>,
    held: Arc<ViewsHeld>,
    kept: Arc<Mutex<Kept>>,
}

impl Drop for ViewHold {
    fn drop(&mut self) {
        let last_of_view =
            (self.held.of(self.view)).is_some_and(|held| held.fetch_sub(1, Ordering::AcqRel) == 1);
        if self.held.all.fetch_sub(1, Ordering::AcqRel) == 1 {
            lock(&self.kept).forget_reads();
        } else if last_of_view {
            lock(&self.kept).forget(self.view);
        }
    }
}

fn hold_view(machine: &Machine, view: View) -> ViewHold {
    machine.views_held.all.fetch_add(1, Ordering::AcqRel);
    let first_of_view =
        (machine.views_held.of(view)).is_some_and(|held| held.fetch_add(1, Ordering::AcqRel) == 0);
    let holds = view
        .holds()
        .iter()
        .map(|(metric, every)| machine.sampler.hold(*metric, *every))
        .collect();
    if first_of_view && view == View::Ports {
        machine.read_ports_now();
    }
    ViewHold {
        view,
        _holds: holds,
        held: Arc::clone(&machine.views_held),
        kept: Arc::clone(&machine.kept),
    }
}

/// What one `detail` reader reads of this machine: the views it holds, and a
/// change after each read of their metrics.
pub(crate) struct DetailFeed {
    machine: Arc<Machine>,
    held: BTreeMap<View, ViewHold>,
    changed: watch::Receiver<u64>,
    /// Whether the next performance section carries the history.
    history_due: bool,
    /// Which rows a top section carries.
    sorted: Sorted,
    /// The count of changes the last section of each view of
    /// [`View::COUNTED`] showed; a view not in it sends its next one.
    shown: BTreeMap<View, u64>,
}

impl DetailFeed {
    pub(super) fn new(machine: Arc<Machine>, views: BTreeSet<View>) -> Self {
        let mut changed = machine.detail_read.subscribe();
        changed.mark_unchanged();
        let mut feed = Self {
            machine,
            held: BTreeMap::new(),
            changed,
            history_due: false,
            sorted: Sorted::Each,
            shown: BTreeMap::new(),
        };
        feed.set_views(views);
        feed
    }

    /// Hold `views` instead of the views held now. The new holds come before
    /// the old ones drop, so a metric both read goes on at its anchor.
    pub(crate) fn set_views(&mut self, views: BTreeSet<View>) {
        let held: BTreeMap<View, ViewHold> = views
            .into_iter()
            .map(|view| (view, hold_view(&self.machine, view)))
            .collect();
        let performance = View::Performance;
        self.history_due |=
            held.contains_key(&performance) && !self.held.contains_key(&performance);
        self.held = held;
        self.shown.clear();
    }

    /// The rows a top section carries from now on.
    pub(crate) fn set_sorted(&mut self, sorted: Sorted) {
        self.sorted = sorted;
        self.shown.remove(&View::Top);
    }

    /// Wait for the next read of a held metric. False once the machine is gone.
    pub(crate) async fn changed(&mut self) -> bool {
        self.changed.changed().await.is_ok()
    }

    /// The frame of each held view now. The history goes in the first
    /// performance frame after performance opens, and in no other; the frame
    /// of a counted view goes only when its reads changed since the last one.
    pub(crate) fn sections(&mut self) -> BTreeMap<View, Value> {
        let kept = lock(&self.machine.kept);
        let history = std::mem::take(&mut self.history_due).then_some(&kept.history);
        let unchanged: BTreeSet<View> = View::COUNTED
            .into_iter()
            .filter(|view| {
                self.shown.insert(*view, kept.changes(*view)) == Some(kept.changes(*view))
            })
            .collect();
        self.held
            .keys()
            .filter(|view| !unchanged.contains(view))
            .map(|view| {
                let history = history.filter(|_| *view == View::Performance);
                let frame = match view {
                    View::Top => top::section(&kept.detail, self.sorted),
                    View::Ports => ports::section(&kept.detail),
                    View::Summary | View::Performance => {
                        section(*view, &kept.detail, kept.volumes.as_ref(), history)
                    }
                };
                (*view, frame)
            })
            .collect()
    }
}

/// The frame of `view`: `daemon`, `state`, `view`, `at`, then its parts.
pub(super) fn section(
    view: View,
    reads: &DetailReads,
    volumes: Option<&Known<Volumes>>,
    history: Option<&History>,
) -> Value {
    let mut unknown = Map::new();
    let mut frame = head(view, reads.at_ms);
    if view == View::Performance {
        totals_into(&mut frame, &mut unknown, reads);
    }
    let disks = list(reads.disks.as_ref(), disk_value);
    insert_known(&mut frame, &mut unknown, "disks", disks);
    let network = list(reads.network.as_ref(), interface_value);
    insert_known(&mut frame, &mut unknown, "network", network);
    gpu::insert(&mut frame, &mut unknown, reads.gpu.as_ref());
    let volumes = volumes.map(|known| known.as_ref().map(volumes_value).map_err(|w| reason(*w)));
    insert_known(
        &mut frame,
        &mut unknown,
        "volumes",
        volumes.unwrap_or(Err(FIRST_READING)),
    );
    frame.insert("unknown".to_owned(), Value::Object(unknown));
    if let Some(history) = history {
        frame.insert("history".to_owned(), history_value(history));
    }
    Value::Object(frame)
}

/// The fields every frame of a view starts with.
pub(super) fn head(view: View, at_ms: Option<u64>) -> Map<String, Value> {
    let mut frame = Map::new();
    frame.insert("daemon".to_owned(), LOCAL.into());
    frame.insert("state".to_owned(), "live".into());
    frame.insert("view".to_owned(), view.name().into());
    frame.insert("at".to_owned(), json!(at_ms));
    frame
}

/// CPU, memory, commit, swap, the up time, the use of each logical processor
/// and what the CPU is, of a performance frame.
fn totals_into(
    frame: &mut Map<String, Value>,
    unknown: &mut Map<String, Value>,
    reads: &DetailReads,
) {
    if let Some(reading) = &reads.totals {
        let entry = Entry::from_reading(LOCAL, reading);
        frame.insert("cpu".to_owned(), json!(entry.cpu));
        frame.insert("memory".to_owned(), json!(entry.memory));
        frame.insert("commit".to_owned(), json!(entry.commit));
        frame.insert("swap".to_owned(), json!(entry.swap));
        unknown.extend(entry.unknown.into_iter().map(|(k, v)| (k, v.into())));
    } else {
        for part in ["cpu", "memory"] {
            frame.insert(part.to_owned(), Value::Null);
            unknown.insert(part.to_owned(), FIRST_READING.into());
        }
        frame.insert("commit".to_owned(), Value::Null);
        frame.insert("swap".to_owned(), Value::Null);
    }
    let uptime = reads.uptime.as_ref().map(uptime_value).ok_or(FIRST_READING);
    insert_known(frame, unknown, "uptime", uptime);
    let cores = match reads.totals.as_ref().map(|reading| &reading.cpu) {
        None => Err(FIRST_READING),
        Some(Err(why)) => Err(reason(*why)),
        Some(Ok(Cpu { cores, .. })) => Ok(json!(cores)),
    };
    insert_known(frame, unknown, "cores", cores);
    let processor = reads.processor.as_ref().map(processor_value);
    insert_known(frame, unknown, "processor", processor.ok_or(FIRST_READING));
}

/// `key` in `frame`, or `null` with its reason in `unknown`.
pub(super) fn insert_known(
    frame: &mut Map<String, Value>,
    unknown: &mut Map<String, Value>,
    key: &str,
    value: Result<Value, &'static str>,
) {
    let value = value.unwrap_or_else(|why| {
        unknown.insert(key.to_owned(), why.into());
        Value::Null
    });
    frame.insert(key.to_owned(), value);
}

/// Each item of a list as `item` writes it, or the reason the list is unknown.
fn list<T>(read: Option<&Known<Vec<T>>>, item: fn(&T) -> Value) -> Result<Value, &'static str> {
    match read {
        None => Err(FIRST_READING),
        Some(Err(why)) => Err(reason(*why)),
        Some(Ok(items)) => Ok(Value::Array(items.iter().map(item).collect())),
    }
}

/// An object of `fields`; each `None` is `null` with its reason in its `unknown`.
pub(super) fn object(
    fields: Vec<(&str, Value)>,
    unknowns: Vec<(&str, Option<&'static str>)>,
) -> Value {
    let mut object: Map<String, Value> =
        fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    let unknown: Map<String, Value> = unknowns
        .into_iter()
        .filter_map(|(k, why)| Some((k.to_owned(), why?.into())))
        .collect();
    object.insert("unknown".to_owned(), Value::Object(unknown));
    Value::Object(object)
}

/// A rate, or the reason word of its `null`.
fn rate(value: Option<u64>) -> (Value, Option<&'static str>) {
    (json!(value), value.is_none().then_some(FIRST_READING))
}

fn disk_value(disk: &Disk) -> Value {
    let (busy, busy_why) = match disk.busy {
        Ok(Some(share)) => (json!(share), None),
        Ok(None) => (Value::Null, Some(FIRST_READING)),
        Err(why) => (Value::Null, Some(reason(why))),
    };
    let (read, read_why) = rate(disk.read_per_second);
    let (write, write_why) = rate(disk.written_per_second);
    object(
        vec![
            ("name", disk.name.clone().into()),
            ("model", json!(disk.model)),
            ("size", json!(disk.size)),
            ("busy", busy),
            ("read", read),
            ("write", write),
        ],
        vec![("busy", busy_why), ("read", read_why), ("write", write_why)],
    )
}

fn interface_value(interface: &Interface) -> Value {
    let (received, received_why) = rate(interface.received_per_second);
    let (sent, sent_why) = rate(interface.sent_per_second);
    object(
        vec![
            ("name", interface.name.clone().into()),
            ("received", received),
            ("sent", sent),
            ("facts", json!(interface.facts.as_ref().map(facts_value))),
        ],
        vec![("received", received_why), ("sent", sent_why)],
    )
}

fn facts_value(facts: &InterfaceFacts) -> Value {
    let ipv4 = facts.ipv4.iter().map(|ip| {
        json!({
            "address": ip.address,
            "mask": ip.mask,
            "prefix": ip.prefix,
        })
    });
    json!({
        "connected": facts.connected,
        "ipv4": ipv4.collect::<Vec<_>>(),
        "ipv6": facts.ipv6,
        "gateway": facts.gateway,
        "mac": facts.mac,
        "bits_per_second": facts.bits_per_second,
    })
}

fn processor_value(processor: &Processor) -> Value {
    let (name, name_why) = top::known(processor.name.clone());
    let (cores, cores_why) = top::known(processor.cores);
    let (logical, logical_why) = top::known(processor.logical);
    object(
        vec![("name", name), ("cores", cores), ("logical", logical)],
        vec![
            ("name", name_why),
            ("cores", cores_why),
            ("logical", logical_why),
        ],
    )
}

fn uptime_value(uptime: &Uptime) -> Value {
    let (seconds, seconds_why) = top::known(uptime.up_seconds);
    let (processes, processes_why) = top::known(uptime.processes);
    let (threads, threads_why) = top::known(uptime.threads);
    object(
        vec![
            ("seconds", seconds),
            ("processes", processes),
            ("threads", threads),
        ],
        vec![
            ("seconds", seconds_why),
            ("processes", processes_why),
            ("threads", threads_why),
        ],
    )
}

/// The local fixed volumes with their space; a volume whose space the system
/// did not give has `null` sizes.
fn volumes_value(volumes: &Volumes) -> Value {
    let read = volumes.volumes.iter().map(|v| {
        json!({
            "mount": v.mount,
            "total": v.total,
            "free": v.free,
            "disks": v.disks,
            "unknown": {},
        })
    });
    let unread = volumes.unreadable.iter().map(|mount| {
        json!({
            "mount": mount,
            "total": null,
            "free": null,
            "unknown": { "total": "failed", "free": "failed" },
        })
    });
    Value::Array(read.chain(unread).collect())
}

/// The history in columns, oldest first, as a chart reads it: the last hour
/// at 5 s, and the last 24 hours at one minute with the mean and the peak.
fn history_value(history: &History) -> Value {
    let hour: Vec<_> = history.hour().collect();
    let day: Vec<_> = history.day().collect();
    let mean = |stat: Option<super::history::Stat>| stat.map(|s| s.mean);
    let peak = |stat: Option<super::history::Stat>| stat.map(|s| s.peak);
    json!({
        "hour": {
            "at": hour.iter().map(|p| p.at_ms).collect::<Vec<_>>(),
            "cpu": hour.iter().map(|p| p.cpu).collect::<Vec<_>>(),
            "memory": hour.iter().map(|p| p.memory).collect::<Vec<_>>(),
        },
        "day": {
            "at": day.iter().map(|m| m.at_ms).collect::<Vec<_>>(),
            "cpu_mean": day.iter().map(|m| mean(m.cpu)).collect::<Vec<_>>(),
            "cpu_peak": day.iter().map(|m| peak(m.cpu)).collect::<Vec<_>>(),
            "memory_mean": day.iter().map(|m| mean(m.memory)).collect::<Vec<_>>(),
            "memory_peak": day.iter().map(|m| peak(m.memory)).collect::<Vec<_>>(),
        },
    })
}
