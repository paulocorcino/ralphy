//! `ralphy changes list|stage|unstage|commit|discard|untrack` — the working-tree
//! change set of a repo, the four acts that move paths through it, and the one
//! that stops tracking a file. Every primitive delegates to an already-public
//! [`mod@ralphy_core::changes`] / [`ralphy_core::worktree`] function; this
//! module is only the guard + clap surface and the output shapes.
//!
//! `list` is read-only and never consults `.ralphy/run.lock` (see
//! `mutate::branch`'s `List` arm). Every other verb inspects it and refuses
//! under [`crate::runlock::LockState::HeldAlive`] before any git WRITE
//! (ADR-0036 §6). Precisely: the one git call the guard does not precede is the
//! read-only `rev-parse --show-toplevel` that LOCATES the lock — it has to run
//! first, and it mirrors `sync.rs`'s ordering.
//!
//! No write takes `--format`: a refusal reaches the workbench only through the
//! non-zero-exit message path (the daemon's Mutate branch collapses a successful
//! exit to `{"status":"ok"}` and discards stdout), so the outcome's own prose is
//! carried on stderr by exiting non-zero.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use ralphy_core::wording::WorkingTreeFailure;
use ralphy_core::worktree::{
    CommitOutcome, DiscardOutcome, StageOutcome, UnstageOutcome, UntrackOutcome,
};

use crate::output::Format;
use crate::runlock;
use crate::runlock::guard_run_lock;

#[derive(Subcommand)]
pub(crate) enum ChangesCommand {
    /// List the changes in the repo that are not committed. Changes nothing.
    List(ChangesListArgs),
    /// Stage these files for the next commit. Refused while a run is working in
    /// the repo.
    Stage(ChangesPathArgs),
    /// Unstage these files. Refused while a run is working in the repo.
    Unstage(ChangesPathArgs),
    /// Commit the staged files. Refused while a run is working in the repo.
    Commit(ChangesCommitArgs),
    /// Throw away the changes in these files. Refused while a run is working in
    /// the repo.
    Discard(ChangesPathArgs),
    /// Stop tracking these files: the next commit removes them from the repo,
    /// and they stay on disk. The old commits still hold them. Refused while a
    /// run is working in the repo.
    Untrack(ChangesPathArgs),
}

#[derive(Args)]
pub(crate) struct ChangesListArgs {
    /// Any folder inside the repo.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// Output: text (the default) or `json`.
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: Format,
}

#[derive(Args)]
pub(crate) struct ChangesPathArgs {
    /// Any folder inside the repo.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// A file path, relative to the repo (repeat for more). Patterns are not
    /// accepted. Stage, unstage and discard take a changed file; untrack takes
    /// a tracked file.
    #[arg(long)]
    pub(crate) path: Vec<String>,
}

#[derive(Args)]
pub(crate) struct ChangesCommitArgs {
    /// Any folder inside the repo.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// The commit message. Write it as `--message=<msg>`, so that a message
    /// that starts with `-` is not read as an option.
    #[arg(long)]
    pub(crate) message: String,
}

/// `ralphy changes list|stage|unstage|commit|discard|untrack`.
pub(crate) fn changes(cmd: ChangesCommand) -> anyhow::Result<()> {
    match cmd {
        ChangesCommand::List(args) => changes_list(&args),
        ChangesCommand::Stage(args) => changes_stage(&args),
        ChangesCommand::Unstage(args) => changes_unstage(&args),
        ChangesCommand::Commit(args) => changes_commit(&args),
        ChangesCommand::Discard(args) => changes_discard(&args),
        ChangesCommand::Untrack(args) => changes_untrack(&args),
    }
}

/// `ralphy changes list [--format json]`. Read-only: no run-lock guard.
fn changes_list(args: &ChangesListArgs) -> anyhow::Result<()> {
    let repo_root = ralphy_core::git::resolve_toplevel(&args.repo)?;
    let list = ralphy_core::changes::changes(&repo_root)?;

    if args.format == Format::Json {
        let out = serde_json::json!({ "changes": list });
        outln!("{out}");
    } else {
        for c in &list {
            match &c.original_path {
                Some(from) => outln!("renamed {from} -> {}", c.path),
                None => outln!("{} {}", status_word(c.status), c.path),
            }
        }
    }
    Ok(())
}

/// Resolve the toplevel and refuse under a live run lock — in that order, and
/// before any `ralphy_core::worktree` call, so a guarded verb reaches no git.
fn guarded_root(repo: &Path, verb: &str) -> anyhow::Result<PathBuf> {
    let repo_root = ralphy_core::git::resolve_toplevel(repo)?;
    let ws = ralphy_core::Workspace::new(&repo_root);
    guard_run_lock(&ws, verb, runlock::pid_is_alive)?;
    Ok(repo_root)
}

/// [`guarded_root`] for a verb whose failure the ADE shows by its code: its
/// refusal under a live run is the catalog's `run-holds-lock`.
fn failure_root(repo: &Path, verb: &str) -> anyhow::Result<PathBuf> {
    let repo_root = ralphy_core::git::resolve_toplevel(repo)?;
    let ws = ralphy_core::Workspace::new(&repo_root);
    if let Err(held) = guard_run_lock(&ws, verb, runlock::pid_is_alive) {
        let failure = WorkingTreeFailure::RunHoldsLock.failure();
        return Err(anyhow::Error::new(failure).context(format!("{held:#}")));
    }
    Ok(repo_root)
}

/// `ralphy changes stage --path <p> [--path <p>…]`.
fn changes_stage(args: &ChangesPathArgs) -> anyhow::Result<()> {
    let repo_root = guarded_root(&args.repo, "changes stage")?;
    match ralphy_core::worktree::stage(&repo_root, &args.path)? {
        StageOutcome::Staged { paths } => outln!("Staged {paths} path(s)."),
        refused @ (StageOutcome::NoPaths | StageOutcome::NotInChangeSet { .. }) => {
            anyhow::bail!(
                "{}",
                refused.reason().unwrap_or_else(|| format!("{refused:?}"))
            )
        }
    }
    Ok(())
}

/// `ralphy changes unstage --path <p> [--path <p>…]`.
fn changes_unstage(args: &ChangesPathArgs) -> anyhow::Result<()> {
    let repo_root = guarded_root(&args.repo, "changes unstage")?;
    match ralphy_core::worktree::unstage(&repo_root, &args.path)? {
        UnstageOutcome::Unstaged { paths } => outln!("Unstaged {paths} path(s)."),
        refused @ (UnstageOutcome::NoPaths | UnstageOutcome::NotInChangeSet { .. }) => {
            anyhow::bail!(
                "{}",
                refused.reason().unwrap_or_else(|| format!("{refused:?}"))
            )
        }
    }
    Ok(())
}

/// `ralphy changes commit --message=<msg>`.
fn changes_commit(args: &ChangesCommitArgs) -> anyhow::Result<()> {
    let repo_root = failure_root(&args.repo, "changes commit")?;
    let outcome = ralphy_core::worktree::commit(&repo_root, &args.message)?;
    if let Some(failure) = outcome.failure() {
        return Err(anyhow::Error::new(failure));
    }
    if let CommitOutcome::Committed { sha } = outcome {
        outln!("Committed {sha}.");
    }
    Ok(())
}

/// `ralphy changes discard --path <p> [--path <p>…]`.
fn changes_discard(args: &ChangesPathArgs) -> anyhow::Result<()> {
    let repo_root = guarded_root(&args.repo, "changes discard")?;
    match ralphy_core::worktree::discard(&repo_root, &args.path)? {
        DiscardOutcome::Discarded { restored, deleted } => {
            writeln!(
                std::io::stdout(),
                "Discarded {restored} path(s), deleted {deleted} untracked path(s)."
            )
            .expect("the report goes to stdout, as println! sent it");
        }
        refused @ (DiscardOutcome::NoPaths
        | DiscardOutcome::NotInChangeSet { .. }
        | DiscardOutcome::Conflicted { .. }
        | DiscardOutcome::NothingInTheWorkingTree { .. }) => {
            anyhow::bail!(
                "{}",
                refused.reason().unwrap_or_else(|| format!("{refused:?}"))
            )
        }
    }
    Ok(())
}

/// `ralphy changes untrack --path <p> [--path <p>…]`.
fn changes_untrack(args: &ChangesPathArgs) -> anyhow::Result<()> {
    let repo_root = failure_root(&args.repo, "changes untrack")?;
    let outcome = ralphy_core::worktree::untrack(&repo_root, &args.path)?;
    if let Some(failure) = outcome.failure() {
        return Err(anyhow::Error::new(failure));
    }
    match outcome {
        UntrackOutcome::Untracked { paths } => outln!("Stopped tracking {paths} path(s)."),
        refused @ (UntrackOutcome::NoPaths | UntrackOutcome::NotTracked { .. }) => {
            anyhow::bail!(
                "{}",
                refused.reason().unwrap_or_else(|| format!("{refused:?}"))
            )
        }
    }
    Ok(())
}

fn status_word(status: ralphy_core::ChangeStatus) -> &'static str {
    use ralphy_core::ChangeStatus::{Added, Conflicted, Deleted, Modified, Renamed, Untracked};
    match status {
        Modified => "modified",
        Added => "added",
        Deleted => "deleted",
        Renamed => "renamed",
        Untracked => "untracked",
        Conflicted => "conflicted",
    }
}
