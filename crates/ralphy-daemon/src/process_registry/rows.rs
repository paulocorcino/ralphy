//! The data the registry keeps: one row per process of a console, and the
//! summary of a console that travels on its session row.

use std::path::PathBuf;

use ralphy_proc_util::container::{ContainerMode, ProcessFacts};
use ralphy_proc_util::process::StartTime;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One process of a console. Its key is the pid AND the start time: a pid
/// that the system gives again to a new process is a new row (ADR-0088 D4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ProcessRow {
    pub(crate) pid: u32,
    /// Creation time, in Unix milliseconds; `None` when it could not be read.
    pub(crate) created: Option<u64>,
    /// The start time that, with the pid, names the process; `None` when unread.
    #[serde(skip)]
    pub(crate) start: Option<StartTime>,
    pub(crate) exe: Option<PathBuf>,
    pub(crate) parent: Option<u32>,
    /// Unix seconds.
    pub(crate) entered_at: u64,
    /// Unix seconds; `None` while the process is a member.
    pub(crate) left_at: Option<u64>,
    /// The last sample of the process; `None` until one read it.
    pub(crate) memory: Option<u64>,
    pub(crate) commit: Option<u64>,
    pub(crate) cpu_ms: Option<u64>,
}

impl ProcessRow {
    pub(super) fn entered(facts: ProcessFacts, now: u64) -> Self {
        Self {
            pid: facts.pid,
            created: facts.created,
            start: facts.start,
            exe: facts.exe,
            parent: facts.parent,
            entered_at: now,
            left_at: None,
            memory: facts.memory,
            commit: facts.commit,
            cpu_ms: facts.cpu_ms,
        }
    }

    pub(super) fn is_member(&self) -> bool {
        self.left_at.is_none()
    }

    /// Keeps the sampled facts of the process.
    pub(super) fn sampled(&mut self, facts: &ProcessFacts) {
        self.memory = facts.memory;
        self.commit = facts.commit;
        self.cpu_ms = facts.cpu_ms;
    }

    /// Whether this row is the process `facts` describes.
    pub(super) fn is(&self, facts: &ProcessFacts) -> bool {
        self.pid == facts.pid && self.start == facts.start
    }
}

/// What the registry can tell about one console, on its session row. A
/// number is bytes, milliseconds or Unix seconds; `None` is unknown, never zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessSummary {
    #[serde(serialize_with = "mode_out", deserialize_with = "mode_in")]
    pub mode: ContainerMode,
    /// The processes that are members now.
    pub count: u32,
    /// Whether every process of the console is in its container.
    pub complete: bool,
    /// Whether the container reports each process, and not only the tree.
    pub per_process: bool,
    pub memory: Option<u64>,
    pub commit: Option<u64>,
    pub cpu_ms: Option<u64>,
    /// How many members are work processes.
    pub work: Option<u32>,
    pub last_activity: Option<u64>,
    /// When the member list was last read.
    pub read_at: u64,
}

impl ProcessSummary {
    /// The summary of a console with `count` members and no sample yet.
    pub(super) fn unsampled(mode: ContainerMode, count: u32, read_at: u64) -> Self {
        Self {
            mode,
            count,
            complete: mode != ContainerMode::ProcessGroup,
            per_process: mode == ContainerMode::Job,
            memory: None,
            commit: None,
            cpu_ms: None,
            work: None,
            last_activity: None,
            read_at,
        }
    }
}

const MODES: [ContainerMode; 3] = [
    ContainerMode::Job,
    ContainerMode::Cgroup,
    ContainerMode::ProcessGroup,
];

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's serialize_with passes a reference"
)]
fn mode_out<S: Serializer>(mode: &ContainerMode, out: S) -> Result<S::Ok, S::Error> {
    out.serialize_str(mode.as_wire())
}

fn mode_in<'de, D: Deserializer<'de>>(input: D) -> Result<ContainerMode, D::Error> {
    let word = String::deserialize(input)?;
    MODES
        .into_iter()
        .find(|mode| mode.as_wire() == word)
        .ok_or_else(|| serde::de::Error::custom(format!("unknown container mode {word:?}")))
}
