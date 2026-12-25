//! The `ports` view of the `detail` level (ADR-0107 D5, D16): the open ports,
//! read once when the first view opens and every 10 s while a view holds them,
//! each with its process, the use of that process and its "Belongs to" (D4).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use ralphy_machine::cgroup::{self, Holder};
use ralphy_machine::ports::join::{self, Port};
use ralphy_machine::ports::{system, Fact, Listener, Listeners, Protocol, Reach, Why};
use ralphy_machine::top::{rated, Process, Ranked};
use ralphy_machine::{owner, services, Known, Unknown};
use ralphy_proc_util::process::{self, ProcessEntry, StartTime};
use serde_json::{json, Map, Value};

use super::belongs::{belongs_to, BelongsTo};
use super::top::{self, belongs_value, ConsoleOf, ConsoleRef, Table};
use super::views::{head, insert_known, object, DetailReads, View, FIRST_READING};
use super::{Machine, MachineMetric};

/// The source of the listening sockets: the machine's reader in production, a fake in tests.
pub(crate) type PortsFn = Box<dyn FnMut() -> PortsRead + Send>;

/// Whether a socket held by the program at a path is part of the system.
pub(crate) type SystemFn = fn(&Listener, Option<&str>) -> bool;

/// One read of the sockets, and of the processes that hold them.
#[derive(Debug, Clone)]
pub(crate) struct PortsRead {
    /// When the processes were read.
    pub(crate) at: Instant,
    /// The logical CPUs of the machine.
    pub(crate) cpus: u32,
    pub(crate) system: SystemFn,
    pub(crate) listeners: Listeners,
    /// The processes the sockets name, by PID; an error when the table is not read.
    pub(crate) processes: Fact<BTreeMap<u32, PortProcess>>,
}

impl Default for PortsRead {
    fn default() -> Self {
        Self {
            at: Instant::now(),
            cpus: 0,
            system: |_, _| false,
            listeners: Listeners::default(),
            processes: Ok(BTreeMap::new()),
        }
    }
}

/// What is read of one process that holds a socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PortProcess {
    /// Its name, its start and its counters.
    pub(crate) counted: Process,
    pub(crate) path: Known<String>,
    pub(crate) owner: Known<String>,
    /// When it started, in milliseconds since the Unix epoch.
    pub(crate) started: Known<u64>,
    /// The services of its PID.
    pub(crate) services: Vec<String>,
    /// What its cgroup names (Linux).
    pub(crate) cgroup: Option<Holder>,
}

impl PortProcess {
    fn start(&self) -> Option<StartTime> {
        self.counted.start.map(StartTime::from_stored)
    }
}

/// One port shown, with its process and what it belongs to.
#[derive(Debug, Clone)]
pub(super) struct PortRow {
    port: Port,
    process: Fact<String>,
    /// Whether the port is part of the operating system.
    system: bool,
    about: Known<About>,
    belongs: BelongsTo,
    console: Option<ConsoleRef>,
}

/// What a row shows of its process beside the name.
#[derive(Debug, Clone)]
struct About {
    used: Ranked,
    path: Known<String>,
    owner: Known<String>,
    started: Known<u64>,
}

/// What the view read: the rows, and why the read stopped before the end.
#[derive(Debug, Clone)]
pub(super) struct PortsReads {
    rows: Vec<PortRow>,
    /// The processes of the rows, which the next read makes its rates from.
    pub(super) table: Table,
    cut: Option<Why>,
}

/// The sockets of this machine now, with the processes that hold them.
pub(super) fn native() -> PortsRead {
    tracing::debug!("machine: the listening sockets are read");
    let listeners = ralphy_machine::ports::read();
    let pids: BTreeSet<u32> = listeners.rows.iter().filter_map(|l| l.pid.ok()).collect();
    let at = Instant::now();
    let processes = match process::table() {
        Ok(entries) => Ok(processes_of(&entries, &pids)),
        Err(e) => {
            tracing::debug!(error = %e, "machine: the process table of the ports is not read");
            Err(Why::Failed)
        }
    };
    PortsRead {
        at,
        cpus: top::logical_cpus(),
        system: system::is_system,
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
                counted: top::process_of(entry),
                path: process::image(entry.pid)
                    .map(|path| path.display().to_string())
                    .ok_or(Unknown::NotAllowed),
                owner: owner::of(entry.pid).and_then(|name| top::not_empty(Some(name))),
                started: entry
                    .start
                    .and_then(StartTime::unix_ms)
                    .ok_or(Unknown::NotAllowed),
                services: services.of(entry.pid).to_vec(),
                cgroup: cgroup::read(entry.pid).ok().flatten(),
            };
            (entry.pid, process)
        })
        .collect()
}

/// The rows of `read`, by port, each with what it belongs to and the use of
/// its process since `previous`.
pub(super) fn reads(
    read: &PortsRead,
    previous: Option<&Table>,
    consoles: &ConsoleOf,
) -> PortsReads {
    let counted = read.processes.iter().flat_map(BTreeMap::values);
    let table = Table {
        at: read.at,
        processes: counted.map(|process| process.counted.clone()).collect(),
    };
    let (earlier, elapsed) = Table::since(previous, read.at);
    let used: BTreeMap<u32, Ranked> = rated(earlier, &table.processes, elapsed, read.cpus)
        .into_iter()
        .map(|ranked| (ranked.pid, ranked))
        .collect();
    let rows = join::ports(read.listeners.rows.clone())
        .into_iter()
        .map(|port| row(port, read, &used, consoles))
        .collect();
    PortsReads {
        rows,
        table,
        cut: read.listeners.cut,
    }
}

fn row(
    port: Port,
    read: &PortsRead,
    used: &BTreeMap<u32, Ranked>,
    consoles: &ConsoleOf,
) -> PortRow {
    let listener = &port.listener;
    let process = listener.pid.and_then(|pid| {
        let processes = read.processes.as_ref().map_err(|why| *why)?;
        processes.get(&pid).ok_or(Why::NoProcess)
    });
    let name = process.and_then(|p| {
        let name = p.counted.name.clone().filter(|name| !name.is_empty());
        name.ok_or(Why::NotAllowed)
    });
    let (belongs, console) = belongs(listener, process.ok(), consoles);
    let path = process.ok().and_then(|p| p.path.as_deref().ok());
    let system = match belongs {
        BelongsTo::Console(_) | BelongsTo::Container(_) => false,
        BelongsTo::Service(_) | BelongsTo::Unknown => (read.system)(listener, path),
    };
    PortRow {
        process: name,
        system,
        about: about(process.ok(), used),
        belongs,
        console,
        port,
    }
}

/// What the row shows of `process`; the system gives nothing of one it hides.
fn about(process: Option<&PortProcess>, used: &BTreeMap<u32, Ranked>) -> Known<About> {
    let process = process.ok_or(Unknown::NotAllowed)?;
    let used = used.get(&process.counted.pid).ok_or(Unknown::NotAllowed)?;
    Ok(About {
        used: used.clone(),
        path: process.path.clone(),
        owner: process.owner.clone(),
        started: process.started,
    })
}

/// What a socket belongs to, by the rule of a process: the console of its
/// process first; then the container or unit of the socket's own cgroup, else
/// of its process; then the service the socket names, else its process's.
pub(super) fn belongs(
    listener: &Listener,
    process: Option<&PortProcess>,
    consoles: &ConsoleOf,
) -> (BelongsTo, Option<ConsoleRef>) {
    let start = process.and_then(PortProcess::start);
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
    let listener = &row.port.listener;
    let (pid, pid_why) = fact(listener.pid);
    let (process, process_why) = fact(row.process.clone());
    let (connections, connections_why) = fact(listener.connections);
    let of = row.about.as_ref().map_err(|why| *why);
    let (cpu, cpu_why) = top::rate(of.and_then(|a| a.used.cpu));
    let (memory, memory_why) = top::known(of.and_then(|a| a.used.memory));
    let (io, io_why) = top::rate(of.and_then(|a| a.used.io));
    let (path, path_why) = top::known(of.and_then(|a| a.path.clone()));
    let (owner, owner_why) = top::known(of.and_then(|a| a.owner.clone()));
    let (started, started_why) = top::known(of.and_then(|a| a.started));
    let addresses: Vec<String> = row.port.addresses.iter().map(ToString::to_string).collect();
    object(
        vec![
            ("port", listener.port.into()),
            ("protocol", protocol_word(listener.protocol).into()),
            ("system", row.system.into()),
            ("address", listener.address.to_string().into()),
            ("addresses", addresses.into()),
            ("reach", reach_word(listener.reach).into()),
            ("pid", pid),
            ("process", process),
            (
                "belongs_to",
                belongs_value(&row.belongs, row.console.as_ref()),
            ),
            ("connections", connections),
            ("cpu", cpu),
            ("memory", memory),
            ("io", io),
            ("path", path),
            ("owner", owner),
            ("started", started),
        ],
        vec![
            ("pid", pid_why),
            ("process", process_why),
            ("connections", connections_why),
            ("cpu", cpu_why),
            ("memory", memory_why),
            ("io", io_why),
            ("path", path_why),
            ("owner", owner_why),
            ("started", started_why),
        ],
    )
}

fn protocol_word(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Tcp => "tcp",
        Protocol::Udp => "udp",
    }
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
