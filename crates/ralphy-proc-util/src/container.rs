//! The container of one console: the kernel object that holds every process
//! of the console from its birth, and the facts read about those processes.
//!
//! Every action on a console goes through its container, never through a pid
//! read from a list (ADR-0088 D5). A fact that could not be read is `None`,
//! never zero (ADR-0088 D12).

mod facts;
#[cfg(windows)]
mod job;
#[cfg(windows)]
mod launcher_side;

pub use facts::{parents, process_facts};
#[cfg(windows)]
pub use job::{Job, JobPort, ReadyEvent};
#[cfg(windows)]
pub use launcher_side::{ignore_ctrl_c, wait_ready};

/// The kind of container that holds a console's processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerMode {
    /// A Windows job object.
    Job,
    /// A Linux cgroup leaf in a delegated systemd unit.
    Cgroup,
    /// A process group, where no container exists.
    ProcessGroup,
}

impl ContainerMode {
    /// The word the CLI JSON, the doctor and the page read.
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Job => "job",
            Self::Cgroup => "cgroup",
            Self::ProcessGroup => "process-group",
        }
    }
}

/// What is known about one process. Every fact is `None` when it is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessFacts {
    pub pid: u32,
    /// Creation time, in milliseconds since the Unix epoch.
    pub created: Option<u64>,
    pub exe: Option<std::path::PathBuf>,
    /// The parent pid; [`parents`] reads it for many processes at once.
    pub parent: Option<u32>,
    /// Resident memory (the working set on Windows), in bytes.
    pub memory: Option<u64>,
    /// Private committed memory, in bytes.
    pub commit: Option<u64>,
    /// User and kernel CPU time, in milliseconds.
    pub cpu_ms: Option<u64>,
}

impl ProcessFacts {
    /// The facts of a process that could not be read.
    pub fn unknown(pid: u32) -> Self {
        Self {
            pid,
            created: None,
            exe: None,
            parent: None,
            memory: None,
            commit: None,
            cpu_ms: None,
        }
    }
}

/// The totals of one container. Every total is `None` when it is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    /// CPU time of every process that was ever a member, in milliseconds.
    pub cpu_ms: Option<u64>,
    /// Bytes read, written and other I/O, of every process that was ever a member.
    pub io_bytes: Option<u64>,
    /// The resident memory of the members alive now, in bytes.
    pub memory: Option<u64>,
    /// The private committed memory of the members alive now, in bytes.
    pub commit: Option<u64>,
}

/// A change in the members of a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberEvent {
    Entered(u32),
    Left(u32),
    /// The container has no member left.
    Empty,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_modes_have_their_wire_words() {
        assert_eq!(ContainerMode::Job.as_wire(), "job");
        assert_eq!(ContainerMode::Cgroup.as_wire(), "cgroup");
        assert_eq!(ContainerMode::ProcessGroup.as_wire(), "process-group");
    }
}
