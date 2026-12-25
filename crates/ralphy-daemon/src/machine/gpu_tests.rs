//! The GPU metric of the `detail` views, with a fake reading source and paused time.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use ralphy_machine::gpu::{Gpu, Gpus};
use ralphy_machine::top::{Ranked, Sort};
use ralphy_machine::{Cpu, Memory, Reading, Unknown, Uptime};
use serde_json::{json, Value};

use super::belongs::BelongsTo;
use super::gpu::{GpuReader, GpuReads, GpuSample, GpuSource};
use super::ports::PortsRead;
use super::top::{self, About, Row, TopReads};
use super::views::DetailReads;
use super::{Devices, DisksFn, Machine, ReadFn, Sorted, View, Warnings};

const LIMIT: Duration = Duration::from_millis(50);

fn reading() -> Reading {
    Reading {
        at_ms: 1_766_400_000_000,
        cpu: Ok(Cpu {
            busy: Some(37.0),
            cores: Vec::new(),
        }),
        memory: Ok(Memory {
            used: 1,
            total: 2,
            commit: None,
            swap: None,
        }),
    }
}

fn card() -> Gpus {
    Gpus {
        gpus: vec![Gpu {
            name: "Card".to_owned(),
            busy: Ok(12.0),
            memory_used: Ok(1_024),
            memory_total: Err(Unknown::Failed),
        }],
        none_because: None,
    }
}

/// A machine whose GPU is read from `source`, and a wait for its next finished read.
fn machine(source: GpuSource) -> (Arc<Machine>, impl Fn()) {
    let gpu = GpuReader::new(source, LIMIT);
    let finished = gpu.waiter();
    let devices = Devices {
        totals: Box::new(|_| reading()),
        processor: Box::new(crate::machine::no_processor),
        uptime: Box::new(|| Uptime {
            up_seconds: Ok(60),
            processes: Ok(1),
            threads: Ok(1),
        }),
        disks: Box::new(|| Ok(Vec::new())),
        network: Box::new(|| Ok(Vec::new())),
        ports: Box::new(PortsRead::default),
        consoles: Box::new(|_, _| None),
        gpu,
    };
    let read: ReadFn = Box::new(|_| reading());
    let volumes: DisksFn = Box::new(|| Ok(ralphy_machine::Volumes::default()));
    let warnings = Box::leak(Box::new(Warnings::new(|| "box".to_owned())));
    let machine = Arc::new(Machine::start_with(read, volumes, devices, warnings));
    (machine, finished)
}

async fn sleep_ms(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

#[tokio::test(start_paused = true)]
async fn the_gpu_is_not_read_without_a_viewer() {
    let reads = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&reads);
    let (machine, finished) = machine(Box::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        GpuSample::none()
    }));
    sleep_ms(60_000).await;
    assert_eq!(reads.load(Ordering::SeqCst), 0, "no view: no GPU read");

    let feed = machine.detail(BTreeSet::from([View::Summary]));
    sleep_ms(5_500).await;
    finished();
    assert_eq!(
        reads.load(Ordering::SeqCst),
        1,
        "the summary reads it at 5 s"
    );
    drop(feed);
    sleep_ms(30_000).await;
    assert_eq!(
        reads.load(Ordering::SeqCst),
        1,
        "the last view gone: no read"
    );
}

#[tokio::test(start_paused = true)]
async fn a_blocked_gpu_read_gives_unknown_for_that_read() {
    let (release, blocked) = mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let (machine, _) = machine(Box::new(move || {
        let waiting = blocked.lock().expect("the test holds no lock");
        assert!(waiting.recv().is_ok(), "the test releases the read");
        GpuSample {
            gpus: card(),
            processes: None,
        }
    }));
    let mut feed = machine.detail(BTreeSet::from([View::Performance]));
    sleep_ms(1_500).await;
    let frame = feed.sections().remove(&View::Performance).expect("a frame");
    assert_eq!(
        frame["cpu"], 37.0,
        "the CPU does not wait for the GPU: {frame}"
    );
    assert_eq!(frame["unknown"]["gpus"], "first_reading", "{frame}");

    sleep_ms(1_000).await;
    let frame = feed.sections().remove(&View::Performance).expect("a frame");
    assert_eq!(frame["cpu"], 37.0, "{frame}");
    assert_eq!(frame["gpus"], Value::Null, "{frame}");
    assert_eq!(frame["unknown"]["gpus"], "timed_out", "{frame}");
    release.send(()).expect("the read still waits");
}

#[test]
fn a_gpu_read_never_waits_and_a_late_sample_is_kept() {
    let (release, blocked) = mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let reader = GpuReader::new(
        Box::new(move || {
            let waiting = blocked.lock().expect("the test holds no lock");
            assert!(waiting.recv().is_ok(), "the test releases the read");
            GpuSample {
                gpus: card(),
                processes: None,
            }
        }),
        Duration::from_secs(600),
    );
    let finished = reader.waiter();

    assert!(reader.read().is_none(), "the first read gives nothing yet");
    release.send(()).expect("the read still waits");
    finished();

    let late = reader.read().expect("the late sample");
    assert_eq!(late.gpus, Ok(card()));
    assert!(reader.read().is_none(), "a sample is given once");
    release.send(()).expect("the next read waits");
}

#[tokio::test(start_paused = true)]
async fn a_sample_from_before_the_views_closed_is_not_shown() {
    let reader = GpuReader::new(
        Box::new(|| GpuSample {
            gpus: card(),
            processes: None,
        }),
        LIMIT,
    );
    let finished = reader.waiter();
    assert!(reader.read().is_none(), "the first read gives nothing yet");
    finished();
    sleep_ms(60_000).await;
    assert!(
        reader.read().is_none(),
        "a sample a minute old is dropped and a new read starts"
    );
    finished();
    assert_eq!(reader.read().map(|read| read.gpus), Some(Ok(card())));
}

#[tokio::test(start_paused = true)]
async fn no_gpu_sends_an_empty_list_and_a_reason() {
    let (machine, finished) = machine(Box::new(GpuSample::none));
    let mut feed = machine.detail(BTreeSet::from([View::Summary]));
    sleep_ms(5_500).await;
    finished();
    sleep_ms(5_000).await;
    let frame = feed.sections().remove(&View::Summary).expect("a frame");
    assert_eq!(frame["gpus"], json!([]), "{frame}");
    assert_eq!(frame["unknown"]["gpus"], "no_gpu", "{frame}");

    let (machine, finished) = self::machine(Box::new(|| GpuSample {
        gpus: card(),
        processes: None,
    }));
    let mut feed = machine.detail(BTreeSet::from([View::Summary]));
    sleep_ms(5_500).await;
    finished();
    sleep_ms(5_000).await;
    let frame = feed.sections().remove(&View::Summary).expect("a frame");
    let gpu = &frame["gpus"][0];
    assert_eq!(gpu["name"], "Card", "{frame}");
    assert_eq!(gpu["busy"], 12.0, "{frame}");
    assert_eq!(gpu["memory_total"], Value::Null, "{frame}");
    assert_eq!(gpu["unknown"]["memory_total"], "failed", "{frame}");
    assert!(frame["unknown"].get("gpus").is_none(), "{frame}");
}

fn row(pid: u32) -> Row {
    Row {
        ranked: Ranked {
            pid,
            start: Some(1),
            name: Some("app.exe".to_owned()),
            cpu: Ok(Some(1.0)),
            memory: Ok(1),
            io: Ok(None),
        },
        about: About {
            path: Err(Unknown::NotAllowed),
            owner: Err(Unknown::NotAllowed),
            belongs: BelongsTo::Unknown,
            console: None,
        },
    }
}

/// The top frame of a table with the process 10, read with `processes` of the GPU.
fn top_row(processes: Option<HashMap<u32, f64>>) -> Value {
    let reads = DetailReads {
        top: TopReads {
            table: None,
            rows: Some(Ok(BTreeMap::from([(Sort::Cpu, vec![row(10)])]))),
        },
        gpu: Some(GpuReads {
            gpus: Ok(card()),
            processes,
        }),
        ..DetailReads::default()
    };
    let frame = top::section(&reads, Sorted::One(Sort::Cpu));
    frame["rows"][0].clone()
}

#[test]
fn only_windows_rows_carry_a_process_gpu() {
    let windows = top_row(Some(HashMap::from([(10, 40.0)])));
    assert_eq!(windows["gpu"], 40.0, "{windows}");
    let linux = top_row(None);
    assert!(linux.get("gpu").is_none(), "{linux}");
}
