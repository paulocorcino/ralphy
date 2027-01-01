//! Starting a session: the home, the guard's folder and the proof, in the one
//! order every call goes through (ADR-0114 D5, D7 and D8).

use std::path::Path;
use std::process::Command;

use anyhow::Result;
use ralphy_adapter_support::HeadlessRun;

use crate::command::{effort_level, headless, Install, Launch, Session};
use crate::proof::{prove, Proof};

/// What a caller chooses for a session.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Setup<'a> {
    pub(crate) install: &'a Install,
    /// The folder the agent works in.
    pub(crate) work_dir: &'a Path,
    /// Where the guard's folder and the log of the proof go.
    pub(crate) files_dir: &'a Path,
    pub(crate) model: Option<&'a str>,
    /// In Ralphy's words.
    pub(crate) effort: Option<&'a str>,
    /// Go on when the guard did not prove that it runs.
    pub(crate) waiver: bool,
}

/// A session that waits for its task.
#[derive(Debug)]
pub(crate) struct Started {
    /// The call that takes the task on stdin.
    pub(crate) cmd: Command,
    pub(crate) session_id: String,
}

#[derive(Debug)]
pub(crate) enum Start {
    Ready(Started),
    /// The vendor did not start a session; see [`Proof::Refused`].
    Refused(HeadlessRun),
}

/// Prepare the home, write the guard, prove it, and give the call for the task.
pub(crate) fn start(setup: Setup<'_>) -> Result<Start> {
    ralphy_proc_util::grok::check_product(&setup.install.program)?;
    crate::home::prepare(setup.install, setup.work_dir)?;
    let exe = ralphy_proc_util::exe::running_exe()?;
    let plugin = crate::guard_plugin::write(setup.files_dir, &exe)?;
    let launch = Launch {
        install: setup.install,
        plugin: &plugin,
        work_dir: setup.work_dir,
        model: setup.model,
        effort: setup.effort.map(effort_level),
    };
    let id = uuid::Uuid::new_v4().to_string();
    let log = setup.files_dir.join("grok-proof.log");
    Ok(match prove(launch, &id, setup.waiver, &log)? {
        Proof::Refused(run) => Start::Refused(run),
        Proof::Proven => Start::Ready(Started {
            cmd: headless(launch, Session::Resume(&id)),
            session_id: id,
        }),
        // The failed proof may have used the first id.
        Proof::Waived => Start::Ready(new_session(launch)),
    })
}

fn new_session(launch: Launch<'_>) -> Started {
    let session_id = uuid::Uuid::new_v4().to_string();
    Started {
        cmd: headless(launch, Session::New(&session_id)),
        session_id,
    }
}
