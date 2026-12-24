//! `ralphy worktree origin start|end`: the daemon notes the trees of the repo
//! when a console starts and records the trees the console made when it ends
//! (ADR-0100 D5). The daemon runs no git itself (ADR-0069), so it spawns these.
//! No run-lock guard: a console works beside a queue run, and the origin
//! record has its own lock.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use clap::{Args, Subcommand};
use ralphy_core::agent_worktrees::{self, OriginId};
use serde::Serialize;

use crate::output::Format;

#[derive(Subcommand)]
pub(crate) enum OriginCommand {
    /// Note the worktrees and branches of the repo as a console starts.
    Start(OriginStartArgs),
    /// Record each worktree made since `origin start` as an Agent worktree,
    /// and print them.
    End(OriginEndArgs),
}

#[derive(Args)]
pub(crate) struct OriginStartArgs {
    /// Any folder inside the repo or inside one of its worktrees.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// The origin: `console:<id>` or `run:<id>`.
    #[arg(long)]
    pub(crate) id: String,

    /// The name of the agent that works in the console.
    #[arg(long)]
    pub(crate) vendor: String,

    /// The process that holds the origin open: it ends when that process ends.
    #[arg(long)]
    pub(crate) owner_pid: u32,
}

#[derive(Args)]
pub(crate) struct OriginEndArgs {
    /// Any folder inside the repo or inside one of its worktrees.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// The origin `origin start` opened: `console:<id>` or `run:<id>`.
    #[arg(long)]
    pub(crate) id: String,

    /// Output: text (the default) or `json`.
    #[arg(long, value_enum, default_value_t)]
    pub(crate) format: Format,
}

/// One worktree the origin made, as `origin end` prints it.
#[derive(Serialize)]
struct NewTree {
    path: String,
    outside_root: bool,
    vendor: String,
}

#[derive(Serialize)]
struct EndReport {
    trees: Vec<NewTree>,
}

/// `ralphy worktree origin start|end`.
pub(super) fn origin(cmd: &OriginCommand) -> Result<()> {
    match cmd {
        OriginCommand::Start(args) => {
            let start = ralphy_core::git::resolve_toplevel(&args.repo)?;
            let id = origin_id(&args.id)?;
            agent_worktrees::open_origin(&start, &id, &args.vendor, args.owner_pid)
        }
        OriginCommand::End(args) => origin_end(args),
    }
}

fn origin_end(args: &OriginEndArgs) -> Result<()> {
    let start = ralphy_core::git::resolve_toplevel(&args.repo)?;
    let id = origin_id(&args.id)?;
    let paths = agent_worktrees::close_origin(&start, &id)?;
    let report = EndReport {
        trees: new_trees(&start, &id, &paths)?,
    };
    if args.format == Format::Json {
        outln!("{}", serde_json::to_string(&report)?);
        return Ok(());
    }
    for tree in &report.trees {
        let place = if tree.outside_root {
            " (outside the primary)"
        } else {
            ""
        };
        outln!("{}{place}", tree.path);
    }
    Ok(())
}

/// The trees at `paths`, as the inventory sees them after the origin closed.
fn new_trees(start: &Path, id: &OriginId, paths: &[String]) -> Result<Vec<NewTree>> {
    let id = id.to_string();
    Ok(agent_worktrees::inventory(start)?
        .into_iter()
        .filter(|t| paths.contains(&t.path))
        .map(|t| NewTree {
            vendor: t
                .origins
                .iter()
                .find(|o| o.origin == id)
                .map_or_else(String::new, |o| o.vendor.clone()),
            path: t.path,
            outside_root: t.outside_root,
        })
        .collect())
}

/// Read `console:<id>` or `run:<id>`.
fn origin_id(text: &str) -> Result<OriginId> {
    let parsed = match text.split_once(':') {
        Some(("console", id)) if !id.is_empty() => OriginId::Console(id.to_owned()),
        Some(("run", id)) if !id.is_empty() => OriginId::Run(id.to_owned()),
        _ => bail!("the origin id is `console:<id>` or `run:<id>`, not `{text}`"),
    };
    Ok(parsed)
}
