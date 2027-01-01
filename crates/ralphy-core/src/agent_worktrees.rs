//! Agent worktrees (ADR-0100): every working tree git lists for a repo, with
//! its kind, its origins and its state. [`open_origin`] notes the trees and
//! branches that exist when a queue run or a console starts; [`close_origin`]
//! records each new tree that is not a Checkout as an Agent worktree of that
//! origin, in `.ralphy/agent-worktrees.json` of the primary. [`inventory`]
//! reads git's list and that record; [`collect`] removes the finished Agent
//! worktrees, and [`remove_one`] removes one on the operator's request. A
//! tree that is not a Checkout and has no origin belongs to the operator (D7).

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::checkouts::{entries, select_workbench, Entry};
use record::{OpenOrigin, Record};

mod collect;
mod record;
mod remove_one;
mod state;

pub use collect::{collect, CollectReport, KeepReason, Kept, KeptBranch, Mode, Refused};
pub use remove_one::{remove_one, Discard};
pub use state::Head;

/// What opened an origin: a queue run or a console, by its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginId {
    Run(String),
    Console(String),
}

impl fmt::Display for OriginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run(id) => write!(f, "run:{id}"),
            Self::Console(id) => write!(f, "console:{id}"),
        }
    }
}

/// What a working tree is to Ralphy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TreeKind {
    /// The main tree of the repo, first in git's list.
    Primary,
    /// A tree the ADE made under `.ralphy/worktrees/`.
    Checkout,
    /// A tree an agent made, with at least one origin in the record.
    AgentWorktree,
    /// Any other tree: the collector never removes it; the operator may.
    Operator,
}

/// Whether an Agent worktree is finished, or the first reason it is not
/// (ADR-0100 D8, D9a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TreeState {
    Finished,
    PendingChanges,
    UniqueCommits,
    LockedLive,
    OriginLive,
    /// The tree is not an Agent worktree; an operator's tree in it loses nothing.
    NotAgent,
}

/// One origin of an Agent worktree: who created it, and when Ralphy saw it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// `run:<id>` or `console:<id>`.
    pub origin: String,
    /// The name of the agent of that run or console.
    pub vendor: String,
    /// When the origin closed and found the tree, RFC 3339.
    pub created: String,
    /// The tree's branch did not exist when the origin opened.
    pub branch_created: bool,
}

/// One working tree of a repo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tree {
    /// The path in git's spelling (forward slashes on Windows).
    pub path: String,
    pub kind: TreeKind,
    /// The checked-out branch; empty when the tree is detached.
    pub branch: String,
    pub origins: Vec<Origin>,
    pub state: TreeState,
    /// The tree is not under the root of the primary.
    pub outside_root: bool,
    /// The commit at its HEAD; `None` when its folder is gone.
    pub head: Option<Head>,
}

/// Every working tree of the repo containing `start`, the primary first, in
/// git's order.
pub fn inventory(start: &Path) -> Result<Vec<Tree>> {
    let entries = entries(start)?;
    let primary = primary_of(&entries)?;
    let record = record::load(Path::new(primary));
    let checkouts = checkout_paths(&entries, primary);
    let mut trees = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let origins = match record.trees.get(&entry.path) {
            Some(recorded) => recorded.clone(),
            None if index > 0 && !checkouts.contains(&entry.path) => {
                live_origins_of(entry, &record)
            }
            None => Vec::new(),
        };
        let kind = kind_of(index, entry, &checkouts, &origins);
        let state = match kind {
            TreeKind::AgentWorktree => agent_state(entry, &origins, &record, Path::new(primary))?,
            TreeKind::Operator => operator_state(entry)?,
            TreeKind::Primary | TreeKind::Checkout => TreeState::NotAgent,
        };
        trees.push(Tree {
            path: entry.path.clone(),
            kind,
            branch: entry.branch.clone(),
            origins,
            state,
            outside_root: state::outside_root(Path::new(&entry.path), Path::new(primary)),
            head: state::head_of(Path::new(&entry.path))?,
        });
    }
    Ok(trees)
}

/// Open `origin` for the repo containing `start`: note the trees and the local
/// branches that exist now, and that `owner_pid` holds the origin open.
pub fn open_origin(start: &Path, origin: &OriginId, vendor: &str, owner_pid: u32) -> Result<()> {
    let entries = entries(start)?;
    let primary = Path::new(primary_of(&entries)?);
    let listed = paths(&entries);
    let opened = OpenOrigin {
        vendor: vendor.to_owned(),
        owner_pid,
        owner_created: owner_start(owner_pid),
        started: crate::ledger::now_ts(),
        trees: listed.clone(),
        branches: crate::git::local_branches(primary).context("listing the local branches")?,
    };
    record::update(primary, |record| {
        record::drop_unlisted(record, &listed);
        record.open.insert(origin.to_string(), opened);
        Ok(())
    })
}

/// Close `origin`: record each tree that is new since it opened and is not a
/// Checkout, with this origin and every other open origin that did not know the
/// tree either (ADR-0100 D5). Returns the paths of the new trees; none when the
/// origin was not open.
pub fn close_origin(start: &Path, origin: &OriginId) -> Result<Vec<String>> {
    let entries = entries(start)?;
    let primary_path = primary_of(&entries)?;
    let checkouts = checkout_paths(&entries, primary_path);
    record::update(Path::new(primary_path), |record| {
        record::drop_unlisted(record, &paths(&entries));
        Ok(close_in(record, &entries, &checkouts, &origin.to_string()))
    })
}

/// Close the origin `id` in `record`; see [`close_origin`].
fn close_in(record: &mut Record, entries: &[Entry], checkouts: &[String], id: &str) -> Vec<String> {
    let Some(opened) = record.open.remove(id) else {
        return Vec::new();
    };
    let created = crate::ledger::now_ts();
    let mut new_trees = Vec::new();
    let new_entries = entries
        .iter()
        .skip(1)
        .filter(|e| !opened.trees.contains(&e.path) && !checkouts.contains(&e.path));
    for entry in new_entries {
        attribute(&mut record.trees, entry, id, &opened, &created);
        for (other_id, other) in record
            .open
            .iter()
            .filter(|(_, o)| !o.trees.contains(&entry.path))
        {
            attribute(&mut record.trees, entry, other_id, other, &created);
        }
        new_trees.push(entry.path.clone());
    }
    new_trees
}

/// The live open origins that did not list `entry` when they opened: the tree
/// is theirs before they close (ADR-0100 D5a). A dead origin gives none, so a
/// tree made by hand after it died stays the operator's (D7).
fn live_origins_of(entry: &Entry, record: &Record) -> Vec<Origin> {
    record
        .open
        .iter()
        .filter(|(id, opened)| !opened.trees.contains(&entry.path) && origin_is_live(record, id))
        .map(|(id, opened)| Origin {
            origin: id.clone(),
            vendor: opened.vendor.clone(),
            created: opened.started.clone(),
            branch_created: !entry.branch.is_empty() && !opened.branches.contains(&entry.branch),
        })
        .collect()
}

/// Add the origin `id` to the record of `entry`'s tree, once.
fn attribute(
    trees: &mut BTreeMap<String, Vec<Origin>>,
    entry: &Entry,
    id: &str,
    opened: &OpenOrigin,
    created: &str,
) {
    let origins = trees.entry(entry.path.clone()).or_default();
    if origins.iter().any(|o| o.origin == id) {
        return;
    }
    origins.push(Origin {
        origin: id.to_owned(),
        vendor: opened.vendor.clone(),
        created: created.to_owned(),
        branch_created: !entry.branch.is_empty() && !opened.branches.contains(&entry.branch),
    });
}

/// The first reason an Agent worktree is not finished, or `Finished`.
fn agent_state(
    entry: &Entry,
    origins: &[Origin],
    record: &Record,
    primary: &Path,
) -> Result<TreeState> {
    if origins.iter().any(|o| origin_is_live(record, &o.origin)) {
        return Ok(TreeState::OriginLive);
    }
    if entry.locked && state::lock_is_live(entry.lock_reason.as_deref()) {
        return Ok(TreeState::LockedLive);
    }
    let tree = Path::new(&entry.path);
    if tree.is_dir() && state::pending_changes(tree)? {
        return Ok(TreeState::PendingChanges);
    }
    if would_lose_commits(entry, primary)? {
        return Ok(TreeState::UniqueCommits);
    }
    Ok(TreeState::Finished)
}

/// What a removal of the operator's tree would lose, so the ADE can say it
/// before the operator confirms; `NotAgent` when it loses nothing. Its branch
/// stays, so only a commit no branch holds is lost.
fn operator_state(entry: &Entry) -> Result<TreeState> {
    let tree = Path::new(&entry.path);
    if !tree.is_dir() {
        return Ok(TreeState::NotAgent);
    }
    if state::pending_changes(tree)? {
        return Ok(TreeState::PendingChanges);
    }
    if state::unique_commits(tree, "HEAD", "")? {
        return Ok(TreeState::UniqueCommits);
    }
    Ok(TreeState::NotAgent)
}

/// Whether removing the tree would lose a commit. With its folder gone, only
/// its branch can still hold one; a detached tree with no folder holds none.
fn would_lose_commits(entry: &Entry, primary: &Path) -> Result<bool> {
    let tree = Path::new(&entry.path);
    if tree.is_dir() {
        return state::unique_commits(tree, "HEAD", &entry.branch);
    }
    if entry.branch.is_empty() {
        return Ok(false);
    }
    let rev = format!("refs/heads/{}", entry.branch);
    state::unique_commits(primary, &rev, &entry.branch)
}

/// An origin has ended when it is no longer open, or when the process that
/// opened it is dead.
fn origin_is_live(record: &Record, id: &str) -> bool {
    record.open.get(id).is_some_and(owner_is_live)
}

/// The start time kept for an owner that was already gone when its origin
/// opened: no live process has it.
const GONE_AT_OPEN: u64 = 0;

/// The start time of `pid`, to tell it later from a process that got its pid.
fn owner_start(pid: u32) -> Option<u64> {
    match ralphy_proc_util::pid::process_created(pid) {
        Some(created) => Some(created),
        None if ralphy_proc_util::pid::pid_is_alive(pid) => None,
        None => Some(GONE_AT_OPEN),
    }
}

fn owner_is_live(origin: &OpenOrigin) -> bool {
    let pid = origin.owner_pid;
    ralphy_proc_util::pid::pid_is_alive(pid)
        && match origin.owner_created {
            Some(created) => ralphy_proc_util::pid::process_created(pid) == Some(created),
            None => !started_after(pid, &origin.started),
        }
}

/// The start of a process on Linux moves with the clock by some seconds.
const CLOCK_SLACK_MS: i64 = 60_000;

/// Whether `pid` started after the RFC 3339 time `opened`: then it is not the
/// owner that opened the origin. `false` when one of the two is not known.
fn started_after(pid: u32, opened: &str) -> bool {
    let started = ralphy_proc_util::process::start_time(pid)
        .and_then(ralphy_proc_util::process::StartTime::unix_ms)
        .and_then(|ms| i64::try_from(ms).ok());
    let opened = ralphy_time::parse_rfc3339(opened).map(|(at, _)| at.as_millisecond());
    matches!((started, opened), (Some(started), Ok(opened)) if started > opened + CLOCK_SLACK_MS)
}

fn kind_of(index: usize, entry: &Entry, checkouts: &[String], origins: &[Origin]) -> TreeKind {
    if index == 0 {
        TreeKind::Primary
    } else if checkouts.contains(&entry.path) {
        TreeKind::Checkout
    } else if origins.is_empty() {
        TreeKind::Operator
    } else {
        TreeKind::AgentWorktree
    }
}

/// The paths of the Checkouts, a Checkout whose folder is gone included.
fn checkout_paths(entries: &[Entry], primary: &str) -> Vec<String> {
    let listed: Vec<Entry> = entries
        .iter()
        .cloned()
        .map(|mut entry| {
            entry.prunable = false;
            entry
        })
        .collect();
    select_workbench(&listed, primary)
        .into_iter()
        .map(|(_, entry)| entry.path.clone())
        .collect()
}

fn paths(entries: &[Entry]) -> Vec<String> {
    entries.iter().map(|e| e.path.clone()).collect()
}

fn primary_of(entries: &[Entry]) -> Result<&str> {
    Ok(entries
        .first()
        .context("git listed no worktree")?
        .path
        .as_str())
}

#[cfg(test)]
mod tests;
