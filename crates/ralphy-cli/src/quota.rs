//! `ralphy quota read <agent> --format json`: one quota reading as one line of
//! JSON that names no vendor. The daemon links no adapter, so it runs this
//! command; the read-out itself is the adapter's (ADR-0098 D2, ADR-0032 §10).

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Subcommand, ValueEnum};
use ralphy_core::quota::{QuotaFailure, QuotaLimit, QuotaReading};
use ralphy_time::Timestamp;
use serde_json::json;

use crate::cli::AgentParser;
use crate::CliAgent;

/// How long the vendor CLI may take to answer before it is stopped.
const READ_LIMIT: Duration = Duration::from_secs(30);

#[derive(Subcommand)]
pub(crate) enum QuotaCommand {
    /// Print the plan quota the agent's CLI reports, as one line. Prints
    /// `none` for an agent that cannot be read, and the reason of a failed
    /// read.
    Read {
        /// The agent whose plan quota is read.
        #[arg(value_parser = AgentParser::<CliAgent>::new())]
        agent: CliAgent,
        /// The form of the line.
        #[arg(long, value_enum, default_value_t)]
        format: QuotaFormat,
    },
}

/// The forms `ralphy quota read` can print.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum QuotaFormat {
    /// One line of JSON.
    #[default]
    Json,
}

/// `ralphy quota read`. Exits 0 whatever the read gives: the line says it.
pub(crate) fn quota(cmd: &QuotaCommand) -> Result<()> {
    let QuotaCommand::Read {
        agent,
        format: QuotaFormat::Json,
    } = *cmd;
    let cwd = std::env::current_dir().context("reading the current folder")?;
    let line = quota_line(agent, Timestamp::now(), || {
        ralphy_agent_codex::read_quota(Path::new("codex"), &cwd, READ_LIMIT)
    });
    outln!("{line}");
    Ok(())
}

/// The line for `agent`, read at `now`; `read_codex` is the Codex read-out.
/// A failure gives its reason only, never text of the vendor's reply (D10).
fn quota_line(
    agent: CliAgent,
    now: Timestamp,
    read_codex: impl FnOnce() -> Result<QuotaReading, QuotaFailure>,
) -> String {
    let name = agent.cli_name();
    let read = match agent {
        CliAgent::Codex => read_codex(),
        CliAgent::Antigravity
        | CliAgent::Claude
        | CliAgent::Copilot
        | CliAgent::Cursor
        | CliAgent::Kimi
        | CliAgent::OpenCode => return json!({"status": "none", "agent": name}).to_string(),
    };
    let line = match read {
        Ok(reading) => json!({"status": "ok", "agent": name, "limits": shown(reading, now)}),
        Err(reason) => json!({"status": "failed", "agent": name, "reason": reason}),
    };
    line.to_string()
}

/// A used limit whose reset time is not later than `now` has already ended,
/// so the line leaves it out (D8 at read time).
fn is_ended(limit: &QuotaLimit, now: Timestamp) -> bool {
    limit.used_percent > 0.0 && limit.resets_at.is_some_and(|at| at <= now)
}

/// The limits of `reading` that are still running at `now`, with the reset
/// times a read at `now` shows (D18).
fn shown(reading: QuotaReading, now: Timestamp) -> Vec<QuotaLimit> {
    reading
        .limits
        .into_iter()
        .filter(|limit| !is_ended(limit, now))
        .map(|limit| QuotaLimit {
            resets_at: limit.shown_reset(now),
            ..limit
        })
        .collect()
}

#[cfg(test)]
mod tests;
