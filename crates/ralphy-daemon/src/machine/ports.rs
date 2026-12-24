//! The `ports` view of the `detail` level (ADR-0107 D5, D16): the listening
//! TCP sockets, read once when the first view opens and every 10 s while a
//! view holds them, each with its process and its "Belongs to" (D4).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ralphy_machine::cgroup::{self, Holder};
use ralphy_machine::ports::{Fact, Listener, Listeners, Reach, Why};
use ralphy_machine::services;
use ralphy_proc_util::process::{self, ProcessEntry, StartTime};
use serde_json::{json, Map, Value};

use super::belongs::{belongs_to, BelongsTo};
use super::top::{belongs_value, ConsoleOf, ConsoleRef};
use super::views::{head, insert_known, object, DetailReads, View, FIRST_READING};
use super::{Machine, MachineMetric};

/// The source of the listening sockets: the machine's reader in production, a fake in tests.
pub(crate) type PortsFn = Box<dyn FnMut() -> PortsRead + Send>;

/// One read of the sockets, and of the processes that hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PortsRead {
    pub(crate) listeners: Listeners,
    /// The processes the sockets name, by PID; an error when the table is not read.
    pub(crate) processes: Fact<BTreeMap<u32, PortProcess>>,
}

impl Default for PortsRead {
    fn default() -> Self {
        Self {
            listeners: Listeners::default(),
            processes: Ok(BTreeMap::new()),
        }
    }
}

/// What is read of one process that holds a socket.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PortProcess {
    pub(crate) start: Option<StartTime>,
    pub(crate) name: Option<String>,
    /// The services of its PID.
    pub(crate) services: Vec<String>,
    /// What its cgroup names (Linux).
    pub(crate) cgroup: Option<Holder>,
}

/// One socket shown, with its process and what it belongs to.
#[derive(Debug, Clone)]
pub(super) struct PortRow {
    listener: Listener,
    process: Fact<String>,
    belongs: BelongsTo,
    console: Option<ConsoleRef>,
}

/// What the view read: the rows, and why the read stopped before the end.
#[derive(Debug, Clone)]
pub(super) struct PortsReads {
    rows: Vec<PortRow>,
    cut: Option<Why>,
}

/// The sockets of this machine now, with the processes that hold them.
pub(super) fn native() -> PortsRead {
    tracing::debug!("machine: the listening sockets are read");
    let listeners = ralphy_machine::ports::read();
    let pids: BTreeSet<u32> = listeners.rows.iter().filter_map(|l| l.pid.ok()).collect();
    let processes = match process::table() {
        Ok(entries) => Ok(processes_of(&entries, &pids)),
        Err(e) => {
            tracing::debug!(error = %e, "machine: the process table of the ports is not read");
            Err(Why::Failed)
        }
    };
    PortsRead {
        listeners,
        processes,
    }
}

fn processes_of(entries: &[ProcessEntry], pids: &BTreeSet<u32>) -> BTreeMap<u32, PortProcess> {
    let pairs: Vec<(u32, Option<u32>)> = entries.iter().map(|e| (e.pid, e.parent)).collect();
    // A failed read of the services names none: those sockets belong to no service by PID.
    let services = services::read(&pairs).unwrap_or_default();
    let holding = entries.iter().filter(|entry| pids.contains(&entry.pid));
    holding
        .map(|entry| {
            let process = PortProcess {
                start: entry.start,
                name: entry.name.clone(),
                services: services.of(entry.pid).to_vec(),
                cgroup: cgroup::read(entry.pid).ok().flatten(),
            };
            (entry.pid, process)
        })
        .collect()
}

/// The rows of `read`, by port and address, each with what it belongs to.
pub(super) fn reads(read: &PortsRead, consoles: &ConsoleOf) -> PortsReads {
    let mut rows: Vec<PortRow> = read
        .listeners
        .rows
        .iter()
        .map(|listener| row(listener, &read.processes, consoles))
        .collect();
    rows.sort_by_key(|row| (row.listener.port, row.listener.address));
    PortsReads {
        rows,
        cut: read.listeners.cut,
    }
}

fn row(
    listener: &Listener,
    processes: &Fact<BTreeMap<u32, PortProcess>>,
    consoles: &ConsoleOf,
) -> PortRow {
    let process = listener.pid.and_then(|pid| {
        let processes = processes.as_ref().map_err(|why| *why)?;
        processes.get(&pid).ok_or(Why::NoProcess)
    });
    let name = process.and_then(|p| {
        let name = p.name.clone().filter(|name| !name.is_empty());
        name.ok_or(Why::NotAllowed)
    });
    let (belongs, console) = belongs(listener, process.ok(), consoles);
    PortRow {
        listener: listener.clone(),
        process: name,
        belongs,
        console,
    }
}

/// What a socket belongs to, by the rule of a process: the console of its
/// process first; then the container or unit of the socket's own cgroup, else
/// of its process; then the service the socket names, else its process's.
pub(super) fn belongs(
    listener: &Listener,
    process: Option<&PortProcess>,
    consoles: &ConsoleOf,
) -> (BelongsTo, Option<ConsoleRef>) {
    let start = process.and_then(|p| p.start);
    let console = listener
        .pid
        .ok()
        .zip(start)
        .and_then(|(pid, start)| consoles(pid, start));
    let cgroup = match &listener.unit {
        Ok(Some(holder)) => Some(holder),
        Ok(None) | Err(_) => process.and_then(|p| p.cgroup.as_ref()),
    };
    let services = process.map_or(&[][..], |p| &p.services[..]);
    let services = match own_service(listener, services) {
        Some(service) => vec![service.to_owned()],
        None => services.to_vec(),
    };
    let console_id = console.as_ref().map(|c| c.id);
    (belongs_to(console_id, cgroup, &services), console)
}

/// The service the socket's owner module names (Windows), when it is one of
/// the services of its PID: a program's own socket names the program's file.
fn own_service<'a>(listener: &Listener, services: &'a [String]) -> Option<&'a str> {
    let module = listener.service.as_ref().ok()?;
    services
        .iter()
        .find(|service| service.eq_ignore_ascii_case(module))
        .map(String::as_str)
}

impl Machine {
    /// Read the sockets now, on a blocking thread, as a sampler read does: a
    /// view that opens shows them before the first 10 s read.
    pub(super) fn read_ports_now(&self) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let sample = Arc::clone(&self.sample);
        runtime.spawn(async move {
            let ports = BTreeSet::from([MachineMetric::Ports]);
            let read = tokio::task::spawn_blocking(move || sample(&ports));
            if let Err(e) = read.await {
                tracing::warn!(error = %e, "machine: a read of the ports failed");
            }
        });
    }
}

/// The frame of the view: the rows, and the reason the list stops early.
pub(super) fn section(reads: &DetailReads) -> Value {
    let mut frame = head(View::Ports, reads.at_ms);
    let mut unknown = Map::new();
    let rows = reads
        .ports
        .as_ref()
        .map(|ports| Value::Array(ports.rows.iter().map(row_value).collect()))
        .ok_or(FIRST_READING);
    insert_known(&mut frame, &mut unknown, "rows", rows);
    let cut = reads.ports.as_ref().and_then(|ports| ports.cut);
    frame.insert("cut".to_owned(), json!(cut.map(Why::text)));
    frame.insert("unknown".to_owned(), Value::Object(unknown));
    Value::Object(frame)
}

fn row_value(row: &PortRow) -> Value {
    let listener = &row.listener;
    let (pid, pid_why) = fact(listener.pid);
    let (process, process_why) = fact(row.process.clone());
    object(
        vec![
            ("port", listener.port.into()),
            ("address", listener.address.to_string().into()),
            ("reach", reach_word(listener.reach).into()),
            ("pid", pid),
            ("process", process),
            (
                "belongs_to",
                belongs_value(&row.belongs, row.console.as_ref()),
            ),
        ],
        vec![("pid", pid_why), ("process", process_why)],
    )
}

/// A fact, or `null` and the reason a person reads.
fn fact<T: Into<Value>>(value: Fact<T>) -> (Value, Option<&'static str>) {
    match value {
        Ok(value) => (value.into(), None),
        Err(why) => (Value::Null, Some(why.text())),
    }
}

fn reach_word(reach: Reach) -> &'static str {
    match reach {
        Reach::ThisMachine => "this_machine",
        Reach::Network => "network",
    }
}
