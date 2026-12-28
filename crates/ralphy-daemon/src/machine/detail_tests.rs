//! The `detail` views on the machine's sampler, with fake readings and
//! paused time.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ralphy_machine::gpu::{Gpu, Gpus};
use ralphy_machine::{
    Cpu, Disk, Interface, InterfaceFacts, Ipv4, Known, Memory, Processor, Reading, Unknown, Uptime,
    Volume,
};
use serde_json::Value;

use super::gpu::{GpuReader, GpuReads};
use super::history::{History, MinutePoint, Point, DAY_POINTS, HOUR_POINTS};
use super::top::TopReads;
use super::views::{section, DetailReads};
use super::Kept;
use super::{Devices, DisksFn, Machine, PortsRead, ReadFn, Sorted, View, Warnings};
use crate::tests::golden;

const GIB: u64 = 1024 * 1024 * 1024;
const AT_MS: u64 = 1_766_400_000_000;

/// How many times each fake source was read.
#[derive(Default)]
struct Calls {
    load: AtomicUsize,
    totals: AtomicUsize,
    disks: AtomicUsize,
    network: AtomicUsize,
    processor: AtomicUsize,
}

impl Calls {
    fn of(&self) -> [usize; 4] {
        [&self.load, &self.totals, &self.disks, &self.network].map(|n| n.load(Ordering::SeqCst))
    }
}

fn reading() -> Reading {
    Reading {
        at_ms: AT_MS,
        cpu: Ok(Cpu {
            busy: Some(37.0),
            cores: vec![Some(50.0), Some(24.0), None],
        }),
        memory: Ok(Memory {
            used: 6 * GIB,
            total: 16 * GIB,
            commit: None,
            swap: None,
        }),
    }
}

fn disk(busy: Known<Option<f64>>) -> Disk {
    Disk {
        name: "Disk 0".to_owned(),
        model: Some("Disk model".to_owned()),
        size: Some(931 * GIB),
        busy,
        read_per_second: Some(1_048_576),
        written_per_second: Some(2_097_152),
    }
}

fn interface(received: Option<u64>) -> Interface {
    Interface {
        name: "Ethernet".to_owned(),
        received_per_second: received,
        sent_per_second: Some(4_096),
        facts: Some(InterfaceFacts {
            connected: true,
            ipv4: vec![Ipv4 {
                address: [192, 0, 2, 7].into(),
                mask: [255, 255, 255, 0].into(),
                prefix: 24,
            }],
            ipv6: vec![[0x2001, 0xdb8, 0, 0, 0, 0, 0, 7].into()],
            gateway: Some([192, 0, 2, 1].into()),
            mac: Some("02:00:5e:00:53:01".to_owned()),
            bits_per_second: Some(1_000_000_000),
        }),
    }
}

fn uptime() -> Uptime {
    Uptime {
        up_seconds: Ok(3_600),
        processes: Ok(312),
        threads: Err(Unknown::NotSupported),
    }
}

/// A CPU of an ARM Linux machine: no name.
fn processor() -> Processor {
    Processor {
        name: Err(Unknown::NotSupported),
        cores: Ok(2),
        logical: Ok(3),
    }
}

/// A machine whose every source is a fake that counts its reads; the disks
/// give what `disks` gives.
fn machine_with(
    disks: impl Fn() -> Known<Vec<Disk>> + Send + 'static,
) -> (Arc<Machine>, Arc<Calls>) {
    let calls = Arc::new(Calls::default());
    let counted = |pick: fn(&Calls) -> &AtomicUsize| {
        let calls = Arc::clone(&calls);
        move || {
            pick(&calls).fetch_add(1, Ordering::SeqCst);
        }
    };
    let (load, totals, read_disks, network, read_processor) = (
        counted(|c| &c.load),
        counted(|c| &c.totals),
        counted(|c| &c.disks),
        counted(|c| &c.network),
        counted(|c| &c.processor),
    );
    let read: ReadFn = Box::new(move |_| {
        load();
        reading()
    });
    let devices = Devices {
        totals: Box::new(move |_| {
            totals();
            reading()
        }),
        uptime: Box::new(uptime),
        processor: Box::new(move || {
            read_processor();
            processor()
        }),
        disks: Box::new(move || {
            read_disks();
            disks()
        }),
        network: Box::new(move || {
            network();
            Ok(vec![interface(Some(8_192))])
        }),
        ports: Box::new(PortsRead::default),
        consoles: Box::new(|_, _| None),
        gpu: GpuReader::none(),
    };
    let volumes: DisksFn = Box::new(|| Ok(ralphy_machine::Volumes::default()));
    let warnings = Box::leak(Box::new(Warnings::new(|| "box".to_owned())));
    let machine = Machine::start_with(read, volumes, devices, warnings);
    (Arc::new(machine), calls)
}

fn machine() -> (Arc<Machine>, Arc<Calls>) {
    machine_with(|| Ok(vec![disk(Ok(Some(25.0)))]))
}

fn one(view: View) -> BTreeSet<View> {
    BTreeSet::from([view])
}

async fn sleep_ms(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test(start_paused = true)]
async fn detail_starts_reads_with_the_first_subscriber_and_stops_with_the_last() {
    let (machine, calls) = machine();
    sleep_ms(10_500).await;
    assert_eq!(calls.of(), [2, 0, 0, 0], "no view: the permanent read only");

    let first = machine.detail(one(View::Performance));
    let second = machine.detail(one(View::Performance));
    sleep_ms(3_500).await;
    let [_, totals, disks, network] = calls.of();
    assert_eq!(
        [totals, disks, network],
        [3, 3, 3],
        "every 1 s, once for both"
    );

    let processor_reads = || calls.processor.load(Ordering::SeqCst);
    assert_eq!(processor_reads(), 1, "the CPU does not change");

    drop(first);
    sleep_ms(2_000).await;
    let [_, totals, ..] = calls.of();
    assert_eq!(totals, 5, "one subscriber left keeps the reads");

    drop(second);
    sleep_ms(10_000).await;
    let [load, totals, disks, network] = calls.of();
    assert_eq!(
        [totals, disks, network],
        [5, 5, 5],
        "no subscriber: no view read"
    );
    assert_eq!(load, 5, "the permanent read goes on");
}

#[tokio::test(start_paused = true)]
async fn a_view_frame_changes_what_is_read() {
    let (machine, calls) = machine();
    let mut feed = machine.detail(one(View::Performance));
    sleep_ms(3_500).await;
    assert_eq!(calls.of()[1..], [3, 3, 3]);

    feed.set_views(one(View::Summary));
    sleep_ms(10_000).await;
    let [_, totals, disks, network] = calls.of();
    assert_eq!(totals, 3, "the summary reads no CPU and memory of its own");
    assert_eq!([disks, network], [5, 5], "disks and network every 5 s");
}

#[tokio::test(start_paused = true)]
async fn performance_reads_the_totals_every_second() {
    let (machine, _calls) = machine();
    let mut feed = machine.detail(one(View::Performance));
    let mut frames = Vec::new();
    let start = tokio::time::Instant::now();
    while start.elapsed() < Duration::from_millis(5_500) {
        let left = Duration::from_millis(5_500).saturating_sub(start.elapsed());
        match tokio::time::timeout(left, feed.changed()).await {
            Ok(true) => frames.push((start.elapsed(), feed.sections())),
            Ok(false) => panic!("the machine is gone"),
            Err(_) => break,
        }
    }
    let seconds: Vec<u64> = frames.iter().map(|(at, _)| at.as_secs()).collect();
    assert_eq!(seconds, [1, 2, 3, 4, 5], "one frame per second");
    for (_, sections) in &frames {
        let frame = &sections[&View::Performance];
        assert_eq!(frame["cpu"], 37.0, "{frame}");
        assert_eq!(frame["memory"]["used"], 6 * GIB, "{frame}");
        assert_eq!(frame["disks"][0]["read"], 1_048_576, "{frame}");
        assert_eq!(frame["network"][0]["received"], 8_192, "{frame}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_history_is_sent_once_when_performance_opens() {
    let (machine, _calls) = machine();
    {
        let mut kept = super::lock(&machine.kept);
        let readings = 25 * 60 * 12;
        for n in 0..readings {
            kept.history.push(Point {
                at_ms: AT_MS + n * 5_000,
                cpu: Some(10.0),
                memory: Some(50.0),
            });
        }
    }
    let mut feed = machine.detail(one(View::Performance));
    let first = feed.sections().remove(&View::Performance).expect("a frame");
    let history = &first["history"];
    let length = |column: &Value| column.as_array().map(Vec::len);
    assert_eq!(length(&history["hour"]["at"]), Some(HOUR_POINTS));
    assert_eq!(length(&history["hour"]["cpu"]), Some(HOUR_POINTS));
    assert_eq!(length(&history["day"]["at"]), Some(DAY_POINTS));
    assert_eq!(length(&history["day"]["cpu_peak"]), Some(DAY_POINTS));

    sleep_ms(1_500).await;
    let later = feed.sections().remove(&View::Performance).expect("a frame");
    assert!(
        later.get("history").is_none(),
        "later frames carry no history"
    );

    feed.set_views(one(View::Summary));
    assert!(feed.sections()[&View::Summary].get("history").is_none());
    feed.set_views(one(View::Performance));
    let reopened = feed.sections().remove(&View::Performance).expect("a frame");
    assert!(
        reopened.get("history").is_some(),
        "performance opened again"
    );
}

#[tokio::test(start_paused = true)]
async fn a_detail_frame_shows_an_unknown_value_with_its_reason() {
    let (machine, _calls) = machine_with(|| Err(Unknown::TimedOut));
    let mut feed = machine.detail(one(View::Performance));
    sleep_ms(1_500).await;
    let frame = feed.sections().remove(&View::Performance).expect("a frame");
    assert_eq!(frame["disks"], Value::Null, "{frame}");
    assert_eq!(frame["unknown"]["disks"], "timed_out", "{frame}");
    assert_eq!(frame["uptime"]["threads"], Value::Null, "{frame}");
    assert_eq!(
        frame["uptime"]["unknown"]["threads"], "not_supported",
        "{frame}"
    );
    assert_eq!(frame["uptime"]["processes"], 312, "{frame}");
    assert_eq!(frame["cores"], serde_json::json!([50.0, 24.0, null]));
    let processor = &frame["processor"];
    assert_eq!(processor["name"], Value::Null, "{frame}");
    assert_eq!(processor["unknown"]["name"], "not_supported", "{frame}");
    assert_eq!(processor["cores"], 2, "{frame}");

    let (machine, _calls) = machine_with(|| Ok(vec![disk(Err(Unknown::NotSupported))]));
    let mut feed = machine.detail(one(View::Summary));
    sleep_ms(5_500).await;
    let frame = feed.sections().remove(&View::Summary).expect("a frame");
    let disk = &frame["disks"][0];
    assert_eq!(disk["busy"], Value::Null, "{frame}");
    assert_eq!(disk["unknown"]["busy"], "not_supported", "{frame}");
    assert_eq!(disk["read"], 1_048_576, "{frame}");
}

#[test]
fn a_frame_says_why_the_cores_and_the_processor_are_not_known() {
    let frame = |reads: &DetailReads| section(View::Performance, reads, None, None);
    let first = frame(&DetailReads::default());
    for key in ["cores", "processor"] {
        assert_eq!(first[key], Value::Null, "{first}");
        assert_eq!(first["unknown"][key], "first_reading", "{first}");
    }
    let refused = frame(&DetailReads {
        totals: Some(Reading {
            cpu: Err(Unknown::NotAllowed),
            ..reading()
        }),
        ..DetailReads::default()
    });
    assert_eq!(refused["cores"], Value::Null, "{refused}");
    assert_eq!(refused["unknown"]["cores"], "not_allowed", "{refused}");
}

/// The performance frame with two hour points and one closed minute: the
/// shape Performance reads.
#[test]
fn the_detail_frame_keeps_its_shape() {
    let reads = DetailReads {
        at_ms: Some(AT_MS),
        totals: Some(reading()),
        uptime: Some(uptime()),
        processor: Some(processor()),
        disks: Some(Ok(vec![
            disk(Ok(Some(25.0))),
            Disk {
                name: "Disk 1".to_owned(),
                ..disk(Ok(None))
            },
        ])),
        network: Some(Ok(vec![
            interface(Some(8_192)),
            Interface {
                name: "Wi-Fi".to_owned(),
                facts: Some(InterfaceFacts::default()),
                ..interface(None)
            },
        ])),
        top: TopReads::default(),
        gpu: Some(GpuReads {
            gpus: Ok(Gpus {
                gpus: vec![Gpu {
                    name: "NVIDIA GeForce RTX 3060".to_owned(),
                    busy: Ok(18.0),
                    memory_used: Ok(GIB),
                    memory_total: Err(Unknown::Failed),
                }],
                none_because: None,
            }),
            processes: None,
        }),
        ports: None,
    };
    let volumes = Ok(ralphy_machine::Volumes {
        volumes: vec![Volume {
            mount: "C:".to_owned(),
            total: 512 * GIB,
            free: 128 * GIB,
            disks: vec!["Disk 1".to_owned()],
        }],
        unreadable: Vec::new(),
    });
    let mut history = History::default();
    for (n, cpu) in [(0_u64, 20.0), (1, 40.0), (12, 30.0)] {
        history.push(Point {
            at_ms: AT_MS + n * 5_000,
            cpu: Some(cpu),
            memory: None,
        });
    }
    let frame = section(View::Performance, &reads, Some(&volumes), Some(&history));
    let minutes: Vec<&MinutePoint> = history.day().collect();
    assert_eq!(minutes.len(), 1, "one closed minute");
    golden::check("machine-detail", frame, &[]);
}

/// Top rows read now, with no process in them.
fn top_rows() -> TopReads {
    TopReads {
        table: None,
        rows: Some(Ok(std::collections::BTreeMap::new())),
    }
}

fn has_top_rows(machine: &Machine) -> bool {
    super::lock(&machine.kept).detail.top.rows.is_some()
}

/// No runtime: the sampler reads nothing, and the test writes the top rows.
#[test]
fn the_top_rows_are_forgotten_when_the_last_top_view_drops() {
    let (machine, _calls) = machine();
    let performance = machine.detail(one(View::Performance));
    let first = machine.detail(one(View::Top));
    let mut second = machine.detail(one(View::Top));
    super::lock(&machine.kept).detail.top = top_rows();
    drop(first);
    assert!(has_top_rows(&machine), "a top view is still held");
    second.set_views(one(View::Performance));
    assert!(
        !has_top_rows(&machine),
        "no top view, while performance is held"
    );
    drop((performance, second));
}

#[test]
fn a_top_read_that_spans_a_reset_is_not_kept() {
    let mut kept = Kept::default();
    let (_, start) = kept.start_top_read();
    kept.end_top_read(start, top_rows());
    assert!(
        kept.detail.top.rows.is_some(),
        "a read with no reset is kept"
    );

    let (_, start) = kept.start_top_read();
    kept.forget(View::Top);
    kept.end_top_read(start, top_rows());
    assert!(
        kept.detail.top.rows.is_none(),
        "the view closed while it read"
    );
}

#[test]
fn a_top_section_goes_out_only_after_the_top_reads_change() {
    let (machine, _calls) = machine();
    let mut feed = machine.detail(BTreeSet::from([View::Top, View::Performance]));
    let views = |feed: &mut super::DetailFeed| feed.sections().into_keys().collect::<Vec<_>>();
    assert_eq!(
        views(&mut feed),
        [View::Performance, View::Top],
        "the first frames"
    );
    assert_eq!(
        views(&mut feed),
        [View::Performance],
        "the top reads did not change"
    );

    {
        let mut kept = super::lock(&machine.kept);
        let (_, start) = kept.start_top_read();
        kept.end_top_read(start, top_rows());
    }
    assert_eq!(
        views(&mut feed),
        [View::Performance, View::Top],
        "a top read"
    );
    feed.set_sorted(Sorted::One(ralphy_machine::top::Sort::Memory));
    assert_eq!(
        views(&mut feed),
        [View::Performance, View::Top],
        "another sort"
    );
}
