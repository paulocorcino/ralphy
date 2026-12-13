//! One quota read: `ralphy quota read <agent> --format json` as a child of the
//! daemon, in the folder `<store>/quota-run/<agent>/`, emptied first. The vendor CLI is
//! the CLI's child, never the daemon's (ADR-0098 D2, D11).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::Context as _;
use tokio::sync::Semaphore;

use super::reading::{self, CliFailure, Limit, Line, LockReason};
use crate::dispatch::{self, Collected, Spawner};

/// The folder of the daemon store that holds one working folder per agent.
pub(crate) const RUN_FOLDER: &str = "quota-run";

/// The quota children that may run at once. They take slots of their own, so
/// they never wait in front of a browser's read.
const QUOTA_CHILDREN: usize = 2;

static QUOTA_SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(QUOTA_CHILDREN)));

/// How long the `ralphy` child may wait for a slot and run. The CLI stops the
/// vendor CLI after 30 s; past this the child is logged and not stopped.
const READ_DEADLINE: Duration = Duration::from_secs(60);

/// What one read gave.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    Reading(Vec<Limit>),
    /// The agent has no read-out.
    None,
    Failed(Why),
    /// The read-out is locked: it runs again only on another version of the CLI.
    Locked {
        reason: LockReason,
        version: Option<String>,
    },
}

/// Why a read gave no reading: the one word its log line holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// The CLI printed a failed line with this reason.
    Cli(CliFailure),
    /// The store folder could not be emptied.
    NoFolder,
    /// The child could not be started or waited for.
    NotStarted,
    /// The child exited with a code that is not 0.
    ExitCode,
    /// No line of the child's output is a line of the agent.
    UnreadableLine,
    StillRunning,
    NoSlot,
}

impl Why {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Why::Cli(failure) => failure.word(),
            Why::NoFolder => "no_folder",
            Why::NotStarted => "not_started",
            Why::ExitCode => "exit_code",
            Why::UnreadableLine => "unreadable_line",
            Why::StillRunning => "still_running",
            Why::NoSlot => "no_slot",
        }
    }
}

/// What runs a quota read: the spawner, the `ralphy` program and the daemon
/// store.
pub(crate) struct Runner {
    pub(crate) spawner: Arc<dyn Spawner>,
    pub(crate) exe: OsString,
    pub(crate) store: PathBuf,
}

impl Runner {
    /// Read the quota of `agent`, named as on the command line. A failure is
    /// logged with the agent and a reason word, never with the child's output
    /// (D10).
    pub(crate) async fn read(&self, agent: &'static str) -> Outcome {
        let (outcome, error) = match self.run(agent).await {
            Ok(outcome) => (outcome, None),
            Err((why, e)) => (Outcome::Failed(why), Some(format!("{e:#}"))),
        };
        match &outcome {
            Outcome::Failed(why) => {
                let (reason, error) = (why.word(), error.as_deref());
                tracing::warn!(agent, reason, error, "a quota read of the daemon failed");
            }
            Outcome::Locked { reason, .. } => {
                let reason = reason.word();
                tracing::warn!(agent, reason, "a quota read-out is locked");
            }
            Outcome::Reading(_) | Outcome::None => {}
        }
        outcome
    }

    /// The read; an error of the daemon's own part comes with its cause.
    async fn run(&self, agent: &'static str) -> Result<Outcome, (Why, anyhow::Error)> {
        let cwd = self.store.join(RUN_FOLDER).join(agent);
        let emptied = tokio::task::spawn_blocking({
            let cwd = cwd.clone();
            move || empty_folder(&cwd)
        })
        .await;
        match emptied {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err((Why::NoFolder, e)),
            Err(e) => return Err((Why::NoFolder, anyhow::Error::new(e))),
        }
        let argv = ["quota", "read", agent, "--format", "json"].map(str::to_owned);
        let spawner = Arc::clone(&self.spawner);
        let slots = Arc::clone(&QUOTA_SLOTS);
        let collected = dispatch::collect_within(
            spawner,
            self.exe.clone(),
            argv.to_vec(),
            cwd,
            None,
            slots,
            READ_DEADLINE,
        )
        .await;
        outcome(collected, agent)
    }
}

/// The outcome of a collected child of `agent`. Only a spawn error comes
/// with its cause: the output of the child is never kept (D10).
fn outcome(collected: Collected, agent: &str) -> Result<Outcome, (Why, anyhow::Error)> {
    let stdout = match collected {
        Collected::Done(Some(0), output) => output.stdout,
        Collected::Done(_, _) => return Ok(Outcome::Failed(Why::ExitCode)),
        Collected::Failed(e) => return Err((Why::NotStarted, e)),
        Collected::StillRunning => return Ok(Outcome::Failed(Why::StillRunning)),
        Collected::NoSlot => return Ok(Outcome::Failed(Why::NoSlot)),
    };
    Ok(match reading::parse(&stdout, agent) {
        Some(Line::Ok(limits)) => Outcome::Reading(limits),
        Some(Line::None) => Outcome::None,
        Some(Line::Failed(failure)) => Outcome::Failed(Why::Cli(failure)),
        Some(Line::Locked { reason, version }) => Outcome::Locked { reason, version },
        None => Outcome::Failed(Why::UnreadableLine),
    })
}

/// Make `folder` an empty folder: remove it with what it holds, then make it.
fn empty_folder(folder: &Path) -> anyhow::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).context("removing the quota folder"),
    }
    std::fs::create_dir_all(folder).context("making the quota folder")
}
