//! The one check with the real engines of this machine. A person runs it, alone
//! and in a release build:
//! `cargo test --release -p ralphy-containers --test probe -- --ignored --nocapture`.
//! Later reads extend this test; they do not add another ignored one.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::io::Write as _;
use std::process::Command;
use std::time::{Duration, Instant};

use futures_util::StreamExt as _;
use ralphy_containers::{Engine, EngineKind, EngineSearch, Found, Limits, TunnelMarker};

const BUSY: usize = 30;
const LABEL: &str = "ralphy.check=1426";
const IMAGE: &str = "alpine:latest";
/// Some CPU, some memory and some disk, about 20 times a second.
const WORK: &str = "while :; do i=0; while [ $i -lt 400 ]; do i=$((i+1)); done; \
    echo $i >>/tmp/w; sleep 0.05; done";
const SAMPLES: u32 = 12;

/// Prints a line of the result, for the person who runs this.
macro_rules! say {
    ($($part:tt)*) => {
        writeln!(std::io::stdout(), $($part)*).expect("the terminal takes a line")
    };
}

/// The containers of the check, removed by ID when this is dropped.
struct Made {
    program: &'static str,
    ids: Vec<String>,
}

impl Made {
    fn start(program: &'static str) -> Self {
        let mut made = Self {
            program,
            ids: Vec::new(),
        };
        for n in 0..BUSY {
            let name = format!("ralphy-check-busy-{n}");
            let run = ["run", "-d", "--name", &name, "--label", LABEL];
            let work = ["--cpus", "0.2", IMAGE, "sh", "-c", WORK];
            let started = Command::new(program).args(run).args(work).output();
            let started = started.expect("the program of the engine starts");
            assert!(started.status.success(), "{started:?}");
            let id = String::from_utf8_lossy(&started.stdout).trim().to_owned();
            made.ids.push(id);
        }
        made
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let remove = Command::new(self.program)
            .args(["rm", "-f"])
            .args(&self.ids)
            .output();
        say!("removed {}: {:?}", self.ids.len(), remove.map(|r| r.status));
    }
}

/// The CPU time of this process and of its engine tunnels. The job is never
/// closed: that would end this process.
#[cfg(windows)]
struct Cpu(std::mem::ManuallyDrop<ralphy_proc_util::container::Job>);

#[cfg(windows)]
impl Cpu {
    fn watch() -> Self {
        use ralphy_proc_util::container::{Job, JobPort};
        let port = JobPort::new().expect("a port");
        let job = Job::create(&port, 1).expect("a job");
        job.assign(std::process::id()).expect("this process joins");
        Self(std::mem::ManuallyDrop::new(job))
    }

    fn spent_ms(&self) -> u64 {
        self.0.totals().cpu_ms.expect("the job counts the CPU")
    }
}

/// Only Windows has engine tunnels, so elsewhere this process is all.
#[cfg(not(windows))]
struct Cpu(u32);

#[cfg(not(windows))]
impl Cpu {
    fn watch() -> Self {
        Self(std::process::id())
    }

    fn spent_ms(&self) -> u64 {
        let facts = ralphy_proc_util::container::process_facts(self.0);
        facts.cpu_ms.expect("the system counts the CPU")
    }
}

async fn engine(kind: EngineKind) -> Option<Engine> {
    let marker = TunnelMarker::new(format!("probe-{}", std::process::id()));
    let found = EngineSearch::this_machine(marker).run().await;
    let mut found = found.expect("the settings are read");
    say!("in time: {:?}", found.tried);
    let late = found.late.take();
    let pick = |found: &Found| {
        let mut engines = found.engines.iter().filter_map(|one| one.answered());
        let engine = engines.find(|(_, facts)| facts.kind == kind);
        engine.map(|(engine, _)| engine.clone())
    };
    if let Some(engine) = pick(&found) {
        return Some(engine);
    }
    let late = late?.answer().await;
    say!("late: {:?}", late.tried);
    pick(&late)
}

/// Reads as the daemon does for an open view: the event stream, and one load
/// sample every 5 s. Returns the share of one core.
async fn percent(engine: &Engine, cpu: &Cpu) -> f64 {
    let every = Limits::default().watch.load;
    let mut changes = engine.changes();
    let sampling = async {
        let mut last = engine.load(None).await.expect("a first sample");
        let (before, started) = (cpu.spent_ms(), Instant::now());
        for _ in 0..SAMPLES {
            tokio::time::sleep(every).await;
            let read = Instant::now();
            last = engine.load(Some(&last)).await.expect("a sample");
            let containers = &last.containers;
            let busy: f64 = containers.iter().filter_map(|one| one.cpu).sum();
            let (count, took) = (containers.len(), read.elapsed());
            say!("  containers={count} busy_percent={busy:.0} took={took:?}");
            assert!(count >= BUSY && busy > 10.0, "the containers are busy");
        }
        let spent = cpu.spent_ms() - before;
        let wall = started.elapsed();
        say!("  cpu_ms={spent} wall_s={:.1}", wall.as_secs_f64());
        Duration::from_millis(spent).as_secs_f64() / wall.as_secs_f64() * 100.0
    };
    let hearing = async { while changes.next().await.is_some_and(|c| c.is_ok()) {} };
    tokio::pin!(sampling);
    tokio::select! {
        percent = &mut sampling => percent,
        () = hearing => panic!("the event stream ended"),
    }
}

#[tokio::test]
#[ignore = "reads the real engines of this machine; a person runs it alone, in a release build"]
async fn the_load_of_30_busy_containers_is_in_the_budget() {
    let cpu = Cpu::watch();
    say!("debug build: {}", cfg!(debug_assertions));
    let mut over = Vec::new();
    let engines = [
        ("docker", EngineKind::DockerLinux),
        ("wslc", EngineKind::WslContainers),
    ];
    for (program, kind) in engines {
        let Some(engine) = engine(kind).await else {
            say!("no {program} engine here");
            continue;
        };
        say!("## {program}");
        let made = Made::start(program);
        let percent = percent(&engine, &cpu).await;
        drop(made);
        say!("RESULT load-budget {program} percent={percent:.2}");
        if percent > 1.0 {
            over.push(program);
        }
    }
    assert!(over.is_empty(), "over 1 % of one core: {over:?}");
}
