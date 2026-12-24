//! The GPU metric of the `detail` views (ADR-0107 D5, D8): the load summary,
//! Performance and Top consumers hold it, and nothing reads it while none of
//! them is on screen. A read can block (a cold PDH query takes 0.5 to 1 s), so
//! it runs on its own thread and the sampler never waits for it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ralphy_machine::gpu::{Gpu, Gpus, NoGpu};
use ralphy_machine::{Known, Unknown};
use serde_json::{json, Map, Value};
use tokio::time::Instant;

use super::top::known;
use super::views::{insert_known, object, FIRST_READING};
use super::wire::reason;

/// How long a read may run before the views say the GPUs did not answer in time.
const TIME_LIMIT: Duration = Duration::from_secs(1);

/// The longest hold interval of the GPU (the load summary and Top, 5 s): a
/// sample started longer ago than this plus the limit is from before the views
/// closed, so it is dropped and not shown as live.
const LONGEST_HOLD: Duration = Duration::from_secs(5);

/// What one read of the GPUs gives.
pub(crate) struct GpuSample {
    pub(crate) gpus: Gpus,
    /// The GPU share of each process, on a system that gives it; `None` elsewhere.
    pub(crate) processes: Option<HashMap<u32, f64>>,
}

/// The source of the GPU readings: the machine's reader in production, a fake in tests.
pub(crate) type GpuSource = Box<dyn FnMut() -> GpuSample + Send>;

/// The last GPU read of the views.
#[derive(Debug, Clone)]
pub(super) struct GpuReads {
    pub(super) gpus: Known<Gpus>,
    pub(super) processes: Option<HashMap<u32, f64>>,
}

impl GpuReads {
    fn unknown(why: Unknown) -> Self {
        Self {
            gpus: Err(why),
            processes: None,
        }
    }
}

impl From<GpuSample> for GpuReads {
    fn from(sample: GpuSample) -> Self {
        Self {
            gpus: Ok(sample.gpus),
            processes: sample.processes,
        }
    }
}

/// The read in progress and the sample of the last one.
#[derive(Default)]
struct Progress {
    /// When the read in progress started; `None` while none runs.
    running_since: Option<Instant>,
    /// The sample of the last finished read and when that read started, not
    /// given to the views yet.
    finished: Option<(Instant, GpuSample)>,
}

/// A source of GPU readings that can block, read on a thread of its own. At
/// most one read runs at a time, so a stuck source never piles up threads.
pub(crate) struct GpuReader {
    source: Arc<Mutex<GpuSource>>,
    limit: Duration,
    progress: Arc<Mutex<Progress>>,
}

impl GpuReader {
    pub(crate) fn new(source: GpuSource, limit: Duration) -> Self {
        Self {
            source: Arc::new(Mutex::new(source)),
            limit,
            progress: Arc::default(),
        }
    }

    pub(super) fn native() -> Self {
        let source = || {
            let sample = ralphy_machine::gpu::read_sample();
            GpuSample {
                gpus: sample.gpus,
                processes: sample.processes,
            }
        };
        Self::new(Box::new(source), TIME_LIMIT)
    }

    /// Returns at once: the sample finished since the last call, if any, and
    /// starts the next read when none runs. `None` means nothing new; a read
    /// that runs past the limit, or does not start, gives the GPUs unknown.
    pub(super) fn read(&self) -> Option<GpuReads> {
        let mut progress = lock(&self.progress);
        if let Some((started, sample)) = progress.finished.take() {
            if started.elapsed() <= LONGEST_HOLD + self.limit {
                if progress.running_since.is_none() {
                    self.start(&mut progress);
                }
                return Some(sample.into());
            }
        }
        let running_since = progress.running_since;
        match running_since {
            None if self.start(&mut progress) => None,
            None => Some(GpuReads::unknown(Unknown::Failed)),
            Some(since) if since.elapsed() > self.limit => {
                Some(GpuReads::unknown(Unknown::TimedOut))
            }
            Some(_) => None,
        }
    }

    /// Starts a read on its own thread; `false` when the thread does not start.
    fn start(&self, progress: &mut Progress) -> bool {
        let source = Arc::clone(&self.source);
        let done = Arc::clone(&self.progress);
        let started = Instant::now();
        let spawned = std::thread::Builder::new()
            .name("ralphy-gpu-read".to_owned())
            .spawn(move || {
                let sample = (source.lock().unwrap_or_else(PoisonError::into_inner))();
                let mut progress = lock(&done);
                progress.finished = Some((started, sample));
                progress.running_since = None;
            });
        progress.running_since = spawned.is_ok().then_some(started);
        spawned.is_ok()
    }
}

fn lock(progress: &Mutex<Progress>) -> MutexGuard<'_, Progress> {
    progress.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `gpus` in a frame: the list, an empty list with the reason there is none,
/// or `null` with the reason the read is not known.
pub(super) fn insert(
    frame: &mut Map<String, Value>,
    unknown: &mut Map<String, Value>,
    read: Option<&GpuReads>,
) {
    let list = match read.map(|read| &read.gpus) {
        None => Err(FIRST_READING),
        Some(Err(why)) => Err(reason(*why)),
        Some(Ok(gpus)) if gpus.gpus.is_empty() => {
            unknown.insert("gpus".to_owned(), none_reason(gpus.none_because).into());
            Ok(json!([]))
        }
        Some(Ok(gpus)) => Ok(Value::Array(gpus.gpus.iter().map(gpu_value).collect())),
    };
    insert_known(frame, unknown, "gpus", list);
}

/// The reason word of a machine with no GPU in the list.
fn none_reason(because: Option<NoGpu>) -> &'static str {
    match because {
        None => "no_gpu",
        Some(NoGpu::NotReadYet) => "not_supported",
    }
}

fn gpu_value(gpu: &Gpu) -> Value {
    let (busy, busy_why) = known(gpu.busy);
    let (used, used_why) = known(gpu.memory_used);
    let (total, total_why) = known(gpu.memory_total);
    object(
        vec![
            ("name", gpu.name.clone().into()),
            ("busy", busy),
            ("memory_used", used),
            ("memory_total", total),
        ],
        vec![
            ("busy", busy_why),
            ("memory_used", used_why),
            ("memory_total", total_why),
        ],
    )
}

#[cfg(test)]
impl GpuSample {
    /// A machine with no GPU.
    pub(crate) fn none() -> Self {
        Self {
            gpus: Gpus {
                gpus: Vec::new(),
                none_because: None,
            },
            processes: None,
        }
    }
}

#[cfg(test)]
impl GpuReader {
    /// A reader of a machine with no GPU.
    pub(crate) fn none() -> Self {
        Self::new(Box::new(GpuSample::none), TIME_LIMIT)
    }

    /// Waits, in real time, until a read has finished and none runs.
    pub(super) fn waiter(&self) -> impl Fn() + use<> {
        let progress = Arc::clone(&self.progress);
        move || {
            for _ in 0..1_000 {
                let now = lock(&progress);
                if now.finished.is_some() && now.running_since.is_none() {
                    return;
                }
                drop(now);
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no GPU read finished in 10 s");
        }
    }
}
