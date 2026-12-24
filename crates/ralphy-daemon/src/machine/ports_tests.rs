//! The `ports` view on the machine's sampler, with a fake source of sockets
//! and paused time, and the "Belongs to" of a socket.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ralphy_machine::ports::{Listener, Listeners, Reach, Why};
use ralphy_machine::{Reading, Unknown, Uptime};
use ralphy_proc_util::process::StartTime;
use serde_json::Value;

use super::belongs::BelongsTo;
use super::gpu::GpuReader;
use super::ports::{belongs, reads, section, PortProcess, PortsRead};
use super::top::{ConsoleOf, ConsoleRef};
use super::views::DetailReads;
use super::{Devices, Machine, View, Warnings};
use crate::tests::golden;

const AT_MS: u64 = 1_766_400_000_000;

fn unknown_reading() -> Reading {
    Reading {
        at_ms: 0,
        cpu: Err(Unknown::NotSupported),
        memory: Err(Unknown::NotSupported),
    }
}

fn listener(port: u16, pid: u32, service: Result<&str, Why>) -> Listener {
    let address = IpAddr::V4(Ipv4Addr::LOCALHOST);
    Listener {
        port,
        address,
        reach: Reach::of(address),
        pid: Ok(pid),
        uid: Err(Why::NotOnThisSystem),
        service: service.map(str::to_owned),
        unit: Err(Why::NotOnThisSystem),
    }
}

fn process(start: u64, name: &str, services: &[&str]) -> PortProcess {
    PortProcess {
        start: Some(StartTime::from_stored(start)),
        name: Some(name.to_owned()),
        services: services.iter().map(|s| (*s).to_owned()).collect(),
        cgroup: None,
    }
}

/// One socket on port 5173, held by the process 4210.
fn one_socket() -> PortsRead {
    PortsRead {
        listeners: Listeners {
            rows: vec![listener(5_173, 4_210, Ok("node.exe"))],
            cut: None,
        },
        processes: Ok(BTreeMap::from([(4_210, process(77, "node.exe", &[]))])),
    }
}

/// A machine whose sockets are `one_socket`, read `reads` times.
fn machine(reads: &Arc<AtomicUsize>) -> Arc<Machine> {
    let counted = Arc::clone(reads);
    let devices = Devices {
        totals: Box::new(|_| unknown_reading()),
        processor: Box::new(crate::machine::no_processor),
        uptime: Box::new(|| Uptime {
            up_seconds: Err(Unknown::NotSupported),
            processes: Err(Unknown::NotSupported),
            threads: Err(Unknown::NotSupported),
        }),
        disks: Box::new(|| Err(Unknown::NotSupported)),
        network: Box::new(|| Err(Unknown::NotSupported)),
        ports: Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            one_socket()
        }),
        consoles: Box::new(|_, _| None),
        gpu: GpuReader::none(),
    };
    let warnings = Box::leak(Box::new(Warnings::new(|| "box".to_owned())));
    let volumes = Box::new(|| Err(Unknown::NotSupported));
    let read = Box::new(|_| unknown_reading());
    Arc::new(Machine::start_with(read, volumes, devices, warnings))
}

fn one(view: View) -> BTreeSet<View> {
    BTreeSet::from([view])
}

#[tokio::test(start_paused = true)]
async fn the_ports_view_sends_on_open() {
    let reads = Arc::new(AtomicUsize::new(0));
    let machine = machine(&reads);
    let mut feed = machine.detail(one(View::Ports));
    let first = feed
        .sections()
        .remove(&View::Ports)
        .expect("a ports frame at the open");
    assert_eq!(first["unknown"]["rows"], "first_reading", "{first}");

    let before_the_tick = Duration::from_secs(9);
    let read = tokio::time::timeout(before_the_tick, feed.changed()).await;
    assert_eq!(read.ok(), Some(true), "a read before the first 10 s tick");
    let frame = feed.sections().remove(&View::Ports).expect("a ports frame");
    let rows = frame["rows"].as_array().expect("the rows are read");
    assert_eq!(rows.len(), 1, "{frame}");
    assert_eq!(rows[0]["port"], 5_173, "{frame}");
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert!(
        !feed.sections().contains_key(&View::Ports),
        "the same read goes once"
    );
}

#[tokio::test(start_paused = true)]
async fn ports_are_read_every_10_s_only_while_shown() {
    let reads = Arc::new(AtomicUsize::new(0));
    let machine = machine(&reads);
    let mut feed = machine.detail(one(View::Ports));
    tokio::time::sleep(Duration::from_secs(25)).await;
    assert_eq!(
        reads.load(Ordering::SeqCst),
        3,
        "at the open, at 10 s and at 20 s"
    );

    feed.set_views(one(View::Performance));
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert_eq!(
        reads.load(Ordering::SeqCst),
        3,
        "no read once the view changed"
    );
}

fn has_ports(machine: &Machine) -> bool {
    super::lock(&machine.kept).detail.ports.is_some()
}

/// No runtime: the sampler reads nothing, and the test writes the ports.
#[test]
fn the_ports_are_forgotten_when_the_last_ports_view_drops() {
    let machine = machine(&Arc::new(AtomicUsize::new(0)));
    let performance = machine.detail(one(View::Performance));
    let first = machine.detail(one(View::Ports));
    let mut second = machine.detail(one(View::Ports));
    super::lock(&machine.kept).detail.ports = Some(reads(&one_socket(), &console_of_4210()));
    drop(first);
    assert!(has_ports(&machine), "a ports view is still held");
    second.set_views(one(View::Performance));
    assert!(
        !has_ports(&machine),
        "no ports view, while performance is held"
    );
    drop((performance, second));
}

/// The console 7 holds the process 4210 that started at 77.
fn console_of_4210() -> ConsoleOf {
    Box::new(|pid, start| {
        (pid == 4_210 && start == StartTime::from_stored(77)).then(|| ConsoleRef {
            id: 7,
            label: "fincal (claude)".to_owned(),
        })
    })
}

#[test]
fn a_console_port_belongs_to_its_console() {
    let socket = listener(5_173, 4_210, Ok("Dnscache"));
    let consoles = console_of_4210();

    let held = process(77, "svchost.exe", &["Dnscache"]);
    let (belongs_to, console) = belongs(&socket, Some(&held), &consoles);
    assert_eq!(belongs_to, BelongsTo::Console(7));
    assert_eq!(console.map(|c| c.label).as_deref(), Some("fincal (claude)"));

    let reused = process(78, "svchost.exe", &["Dnscache"]);
    let (belongs_to, _) = belongs(&socket, Some(&reused), &consoles);
    assert_eq!(
        belongs_to,
        BelongsTo::Service(vec!["Dnscache".to_owned()]),
        "a PID reused by another process is not the console's"
    );
}

#[test]
fn a_port_with_an_owner_module_belongs_to_its_service() {
    let socket = listener(135, 1_748, Ok("RpcSs"));
    let host = process(5, "svchost.exe", &["RpcEptMapper", "RpcSs"]);
    let (belongs_to, console) = belongs(&socket, Some(&host), &console_of_4210());
    assert_eq!(belongs_to, BelongsTo::Service(vec!["RpcSs".to_owned()]));
    assert_eq!(console, None);
}

#[test]
fn the_ports_frame_keeps_its_shape() {
    let any = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    let mut refused = listener(445, 4, Err(Why::NotAllowed));
    refused.address = any;
    refused.reach = Reach::of(any);
    let mut gone = listener(8_080, 9_000, Err(Why::NotAllowed));
    gone.pid = Err(Why::OtherUser);
    let read = PortsRead {
        listeners: Listeners {
            rows: vec![
                listener(135, 1_748, Ok("RpcSs")),
                listener(5_173, 4_210, Ok("node.exe")),
                refused,
                gone,
            ],
            cut: Some(Why::ShortTable),
        },
        processes: Ok(BTreeMap::from([
            (1_748, process(5, "svchost.exe", &["RpcSs"])),
            (4_210, process(77, "node.exe", &[])),
        ])),
    };
    let detail = DetailReads {
        at_ms: Some(AT_MS),
        ports: Some(reads(&read, &console_of_4210())),
        ..DetailReads::default()
    };
    let frame = section(&detail);
    let ports: Vec<&Value> = frame["rows"].as_array().into_iter().flatten().collect();
    assert_eq!(ports.len(), 4, "{frame}");
    golden::check("machine-detail--ports", frame, &[]);
}
