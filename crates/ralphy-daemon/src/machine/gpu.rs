//! The GPU metric of the `detail` views (ADR-0107 D5, D8): the load summary,
//! Performance and Top consumers hold it, and nothing reads it while none of
//! them is on screen. The first read can block, so it runs under a time limit.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ralphy_machine::gpu::{Gpu, Gpus, NoGpu};
use ralphy_machine::{Known, Unknown};
use serde_json::{json, Map, Value};

use super::top::known;
use super::views::{insert_known, object, FIRST_READING};
use super::wire::reason;

/// How long a view waits for one read of the GPUs.
const TIME_LIMIT: Duration = Duration::from_secs(1);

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

/// A source of GPU readings that can block. At most one read runs at a time:
/// while one is still blocked, the next one is unknown at once, so a stuck
/// source never piles up threads.
pub(crate) struct GpuReader {
    source: Arc<Mutex<GpuSource>>,
    limit: Duration,
    waiting: Arc<AtomicBool>,
}

impl GpuReader {
    pub(crate) fn new(source: GpuSource, limit: Duration) -> Self {
        Self {
            source: Arc::new(Mutex::new(source)),
            limit,
            waiting: Arc::new(AtomicBool::new(false)),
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

    /// One read, waited for at most the limit; past it, the GPUs are unknown for this read.
    pub(super) fn read(&self) -> GpuReads {
        if self.waiting.swap(true, Ordering::AcqRel) {
            return GpuReads::unknown(Unknown::TimedOut);
        }
        let (answer, answered) = mpsc::sync_channel(1);
        let source = Arc::clone(&self.source);
        let waiting = Arc::clone(&self.waiting);
        let spawned = std::thread::Builder::new()
            .name("ralphy-gpu-read".to_owned())
            .spawn(move || {
                let sample = (source.lock().unwrap_or_else(PoisonError::into_inner))();
                // Past the limit the caller stopped waiting: the late sample is dropped.
                if let Err(late) = answer.send(sample) {
                    drop(late.0);
                }
                waiting.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.waiting.store(false, Ordering::Release);
            return GpuReads::unknown(Unknown::Failed);
        }
        match answered.recv_timeout(self.limit) {
            Ok(sample) => GpuReads {
                gpus: Ok(sample.gpus),
                processes: sample.processes,
            },
            Err(RecvTimeoutError::Timeout) => GpuReads::unknown(Unknown::TimedOut),
            Err(RecvTimeoutError::Disconnected) => GpuReads::unknown(Unknown::Failed),
        }
    }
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
}
