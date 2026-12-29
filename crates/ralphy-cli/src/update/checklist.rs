//! `ralphy update --checklist`: what a computer must know before it updates this one (ADR-0067,
//! amendment of 2026-12-29, V5).
//!
//! The new binary answers it, before it takes the place of the old one, so a host with an old
//! Ralphy answers the same questions as a new one. It gives facts: the computer that asked
//! decides. That computer can run another version, so the format changes only by addition. An
//! absent fact is "not known".

use std::path::Path;

use anyhow::{Context, Result};
use ralphy_daemon::{registry, release, update_record};
use serde::{Deserialize, Serialize};

use crate::daemon::{about, describe, locate, successor};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Checklist {
    /// The version of this binary, the new one.
    pub(crate) version: String,
    pub(crate) update_in_progress: Option<bool>,
    /// The bytes that the update writes, and the bytes that are free there.
    pub(crate) needs_bytes: Option<u64>,
    pub(crate) free_bytes: Option<u64>,
    pub(crate) daemon_runs: bool,
    /// Whether the daemon runs, or starts, from the folder of this binary.
    pub(crate) runs_from_here: Option<bool>,
    /// Whether the daemon starts again after a reboot.
    pub(crate) starts_again: Option<bool>,
    pub(crate) consoles: Option<usize>,
    /// The open consoles whose agent has a turn that did not end: it works, or it waits for
    /// an answer.
    pub(crate) consoles_at_work: Option<usize>,
    /// The open consoles that do not say what they do, such as a shell.
    pub(crate) consoles_silent: Option<usize>,
    pub(crate) runs: Option<usize>,
    /// Whether a person uses the ADE of this computer now.
    pub(crate) person_present: Option<bool>,
}

pub(super) fn print() -> Result<()> {
    let store = ralphy_daemon::auth::store_dir()?;
    let line = serde_json::to_string(&read(&store)).context("serializing the checklist")?;
    outln!("{line}");
    Ok(())
}

fn read(store: &Path) -> Checklist {
    let before = successor::before(store);
    let daemon_runs = describe::own_daemon_alive(store);
    let mut list = Checklist {
        version: ralphy_daemon::VERSION.to_owned(),
        update_in_progress: known(update_record::read_in(store))
            .map(|record| record.is_some_and(|record| record.in_progress())),
        daemon_runs,
        starts_again: starts_again(before.autostart),
        runs: known(registry::load_from(&store.join("repos.toml"))).and_then(|r| live_runs(&r)),
        ..Checklist::default()
    };
    if let Some(binary) = known(ralphy_proc_util::exe::running_exe()) {
        // The new binary is copied to its place, and the old one stays beside it.
        list.needs_bytes = std::fs::metadata(&binary).ok().map(|file| file.len());
        list.free_bytes = binary.parent().and_then(release::free_space_at);
        list.runs_from_here = before
            .program
            .and_then(|program| same_folder(&program, &binary));
    }
    if daemon_runs {
        ask_the_daemon(store, &mut list);
    } else {
        (list.consoles, list.consoles_at_work) = (Some(0), Some(0));
        list.consoles_silent = Some(0);
        list.person_present = Some(false);
    }
    list
}

fn same_folder(one: &Path, other: &Path) -> Option<bool> {
    let folder = |file: &Path| file.parent()?.canonicalize().ok();
    Some(folder(one)? == folder(other)?)
}

/// Under systemd a user service starts with the system only when its account lingers. The
/// other systems start the daemon at sign-in.
fn starts_again(autostart: bool) -> Option<bool> {
    match crate::doctor::linger() {
        Some(read) if autostart => read.0,
        _ => Some(autostart),
    }
}

/// The runs that work now; `None` when one cannot be read, which a newer Ralphy can write.
fn live_runs(store: &registry::RegistryStore) -> Option<usize> {
    let roots = store.repos.values().filter(|entry| entry.reachable());
    let mut live = 0;
    for entry in roots {
        let root = Path::new(&entry.path);
        let runs = ralphy_run_snapshot::list_runs(root, ralphy_proc_util::pid_is_alive);
        if !runs.unreadable.is_empty() {
            return None;
        }
        live += runs.live.len();
    }
    Some(live)
}

/// What only the daemon knows. It can be old: the fields it does not give stay unknown.
fn ask_the_daemon(store: &Path, list: &mut Checklist) {
    #[derive(Deserialize)]
    struct Console {
        #[serde(default)]
        agent_state: Option<AgentState>,
    }
    #[derive(Deserialize)]
    struct AgentState {
        #[serde(default)]
        state: Option<String>,
    }
    #[derive(Deserialize)]
    struct Attention {
        #[serde(default)]
        present: Option<bool>,
    }
    let port = locate::daemon_port(store);
    let consoles: Option<Vec<Console>> = known(about::get(store, port, "/api/sessions?local=1"));
    if let Some(consoles) = consoles {
        let states: Vec<Option<&str>> = consoles
            .iter()
            .map(|console| console.agent_state.as_ref()?.state.as_deref())
            .collect();
        let count = |wanted: &[&str]| {
            let known = states.iter().flatten();
            known.filter(|state| wanted.contains(state)).count()
        };
        let at_work = count(&["working", "waiting"]);
        list.consoles_at_work = Some(at_work);
        list.consoles_silent = Some(consoles.len() - at_work - count(&["done"]));
        list.consoles = Some(consoles.len());
    }
    let attention: Option<Attention> = known(about::get(store, port, "/api/attention?local=1"));
    list.person_present = attention.and_then(|attention| attention.present);
}

/// A fact that cannot be read is not known, never good.
fn known<T>(read: Result<T>) -> Option<T> {
    read.inspect_err(|e| tracing::warn!(error = %format!("{e:#}"), "a fact is not known"))
        .ok()
}

#[cfg(test)]
mod tests;
