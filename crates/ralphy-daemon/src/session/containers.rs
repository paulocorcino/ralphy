//! The container each console starts in (ADR-0088 D2, D3): a job on Windows,
//! a cgroup leaf on Linux in a delegated systemd unit, else a process group.
//! The OS calls live in `ralphy_proc_util::container`; this module chooses the
//! mode once and runs the steps of one launch in their fixed order.

use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(any(windows, target_os = "linux"))]
use anyhow::Context as _;
use anyhow::Result;
use ralphy_proc_util::container::{Container, ContainerMode};
use ralphy_pty::{PtyCommand, PtySession};

use super::SessionId;

/// How this daemon puts each console in a container, chosen once at start.
pub struct Containers {
    launcher: PathBuf,
    kind: Kind,
    #[cfg(all(windows, debug_assertions))]
    failing_assignments: bool,
}

impl std::fmt::Debug for Containers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Containers")
            .field("launcher", &self.launcher)
            .field("mode", &self.mode())
            .finish_non_exhaustive()
    }
}

enum Kind {
    #[cfg(windows)]
    Job(std::sync::Arc<ralphy_proc_util::container::JobPort>),
    #[cfg(target_os = "linux")]
    Cgroup(PathBuf),
    #[cfg(unix)]
    ProcessGroup,
}

impl Containers {
    /// The containers of this platform, started through `launcher` (the
    /// `ralphy` binary). Logs the mode once, and why it is not a stronger one.
    pub fn detect(launcher: PathBuf) -> Result<Self> {
        let kind = detect_kind()?;
        let containers = Self {
            launcher,
            kind,
            #[cfg(all(windows, debug_assertions))]
            failing_assignments: false,
        };
        tracing::info!(
            mode = containers.mode().as_wire(),
            "consoles start in a container"
        );
        Ok(containers)
    }

    /// The same containers, whose assignment of a launcher to its job always
    /// fails: a test of the failure path. Not in a release build.
    #[cfg(all(windows, debug_assertions))]
    #[doc(hidden)]
    #[must_use]
    pub fn failing_assignments(mut self) -> Self {
        self.failing_assignments = true;
        self
    }

    pub fn mode(&self) -> ContainerMode {
        match self.kind {
            #[cfg(windows)]
            Kind::Job(_) => ContainerMode::Job,
            #[cfg(target_os = "linux")]
            Kind::Cgroup(_) => ContainerMode::Cgroup,
            #[cfg(unix)]
            Kind::ProcessGroup => ContainerMode::ProcessGroup,
        }
    }

    /// The first step of a launch: the container of console `id`, made
    /// before its first process starts.
    pub(super) fn launch(&self, id: SessionId) -> Result<Launch<'_>> {
        let pending = match &self.kind {
            #[cfg(windows)]
            Kind::Job(port) => job_launch(port, id)?,
            #[cfg(target_os = "linux")]
            Kind::Cgroup(unit) => Pending::Cgroup(
                ralphy_proc_util::container::Leaf::make(unit, id)
                    .context("making the console's cgroup leaf")?,
            ),
            #[cfg(unix)]
            Kind::ProcessGroup => Pending::Group,
        };
        Ok(Launch {
            containers: self,
            pending,
        })
    }

    /// The port that reports the members of every console job.
    #[cfg(windows)]
    pub(crate) fn job_port(&self) -> std::sync::Arc<ralphy_proc_util::container::JobPort> {
        match &self.kind {
            Kind::Job(port) => std::sync::Arc::clone(port),
        }
    }

    #[cfg(all(windows, debug_assertions))]
    fn assignment_refused(&self) -> bool {
        self.failing_assignments
    }

    #[cfg(all(windows, not(debug_assertions)))]
    #[expect(clippy::unused_self, reason = "the debug build reads a test switch")]
    fn assignment_refused(&self) -> bool {
        false
    }
}

/// The container of one launch, made, with no process in it yet.
pub(super) struct Launch<'a> {
    containers: &'a Containers,
    pending: Pending,
}

enum Pending {
    #[cfg(windows)]
    Job {
        job: ralphy_proc_util::container::Job,
        ready: ralphy_proc_util::container::ReadyEvent,
        name: String,
    },
    #[cfg(target_os = "linux")]
    Cgroup(ralphy_proc_util::container::Leaf),
    #[cfg(unix)]
    Group,
}

/// The container of a live console, and what must live as long as it.
#[derive(Debug)]
pub(super) struct Contained {
    pub(super) container: std::sync::Arc<Container>,
    // The launcher may still open the event after it was set.
    #[cfg(windows)]
    _ready: ralphy_proc_util::container::ReadyEvent,
}

impl Launch<'_> {
    /// Starts `cmd` in a PTY, through the launcher when the mode needs one. A
    /// process group needs none: the PTY makes its child the leader of a new group.
    pub(super) fn spawn(&self, cmd: PtyCommand) -> Result<PtySession> {
        match self.launcher_args() {
            Some(args) => PtySession::spawn_through(cmd, &self.containers.launcher, args),
            None => PtySession::spawn(cmd),
        }
    }

    #[cfg_attr(
        windows,
        expect(
            clippy::unnecessary_wraps,
            reason = "a process group needs no launcher"
        )
    )]
    fn launcher_args(&self) -> Option<Vec<OsString>> {
        match &self.pending {
            #[cfg(windows)]
            Pending::Job { name, .. } => Some(launcher_line("--wait-event", name.into())),
            #[cfg(target_os = "linux")]
            Pending::Cgroup(leaf) => Some(launcher_line("--cgroup", leaf.dir().into())),
            #[cfg(unix)]
            Pending::Group => None,
        }
    }

    /// Puts the first process, `pid`, in the container. On an error the caller
    /// ends that process, and the console does not start.
    #[cfg_attr(
        not(windows),
        expect(clippy::unnecessary_wraps, reason = "only a job assignment can fail")
    )]
    pub(super) fn enter(self, pid: u32) -> Result<Contained> {
        match self.pending {
            #[cfg(windows)]
            Pending::Job { job, ready, .. } => {
                if self.containers.assignment_refused() {
                    anyhow::bail!("the console's job refused its first process");
                }
                job.assign(pid).context("putting the console in its job")?;
                // Only now may the launcher start the agent.
                ready
                    .set()
                    .context("telling the launcher its job is ready")?;
                Ok(Contained {
                    container: Container::Job(job).into(),
                    _ready: ready,
                })
            }
            #[cfg(target_os = "linux")]
            Pending::Cgroup(leaf) => Ok(Contained {
                container: Container::Cgroup(leaf).into(),
            }),
            #[cfg(unix)]
            Pending::Group => Ok(Contained {
                container: Container::ProcessGroup(ralphy_proc_util::container::ProcessGroup::new(
                    pid,
                ))
                .into(),
            }),
        }
    }
}

#[cfg(windows)]
fn detect_kind() -> Result<Kind> {
    let port = ralphy_proc_util::container::JobPort::new()
        .context("making the completion port of the console jobs")?;
    Ok(Kind::Job(std::sync::Arc::new(port)))
}

/// The job of console `id` and the event its launcher waits on, named with
/// this process's id so two daemons never share one.
#[cfg(windows)]
fn job_launch(port: &ralphy_proc_util::container::JobPort, id: SessionId) -> Result<Pending> {
    let job =
        ralphy_proc_util::container::Job::create(port, id).context("making the console's job")?;
    let name = format!("ralphy-console-ready-{}-{id}", std::process::id());
    let ready = ralphy_proc_util::container::ReadyEvent::create(&name)
        .context("making the console's ready event")?;
    Ok(Pending::Job { job, ready, name })
}

#[cfg(target_os = "linux")]
#[expect(clippy::unnecessary_wraps, reason = "the Windows arm can fail")]
fn detect_kind() -> Result<Kind> {
    match delegated_unit() {
        Ok(unit) => Ok(Kind::Cgroup(unit)),
        Err(why) => {
            tracing::info!(
                mode = ContainerMode::ProcessGroup.as_wire(),
                reason = %format!("{why:#}"),
                "no delegated cgroup; each console is a process group"
            );
            match ralphy_proc_util::container::become_subreaper() {
                Ok(()) => super::orphans::keep_reaping(),
                Err(e) => {
                    tracing::warn!(
                        error = %e,
                        "an orphan of a console will not return to the daemon"
                    );
                }
            }
            Ok(Kind::ProcessGroup)
        }
    }
}

/// The unit cgroup of this daemon, prepared to hold console leaves.
#[cfg(target_os = "linux")]
fn delegated_unit() -> Result<PathBuf> {
    use ralphy_proc_util::container::{apply, prepare_steps, unit_dir};
    let text = std::fs::read_to_string("/proc/self/cgroup").context("reading /proc/self/cgroup")?;
    let unit = unit_dir(&text, std::path::Path::new("/sys/fs/cgroup"))
        .context("the daemon runs in the root cgroup")?;
    apply(&prepare_steps(&unit, std::process::id()))?;
    Ok(unit)
}

#[cfg(all(unix, not(target_os = "linux")))]
#[expect(clippy::unnecessary_wraps, reason = "the Windows arm can fail")]
fn detect_kind() -> Result<Kind> {
    Ok(Kind::ProcessGroup)
}

/// The launcher's subcommand and its one option, before the `--` and the agent.
#[cfg(any(windows, target_os = "linux"))]
fn launcher_line(option: &str, value: OsString) -> Vec<OsString> {
    vec!["console-launcher".into(), option.into(), value]
}
