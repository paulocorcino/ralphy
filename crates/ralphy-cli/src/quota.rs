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

/// How long `claude --version` may take.
const VERSION_LIMIT: Duration = Duration::from_secs(5);

#[derive(Subcommand)]
pub(crate) enum QuotaCommand {
    /// Print the plan quota the agent's CLI reports, as one line. Prints
    /// `none` for an agent that cannot be read, the reason of a failed read,
    /// and `locked` for a read-out that must not run again until the version
    /// of the agent's CLI changes.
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
    let claude = ralphy_proc_util::locate_program("claude").unwrap_or_else(|| "claude".into());
    let line = quota_line(
        agent,
        Timestamp::now(),
        || ralphy_proc_util::hook_form::read_version(&claude, VERSION_LIMIT),
        || match agent {
            CliAgent::Claude => ralphy_agent_claude::read_quota(&claude, &cwd, READ_LIMIT),
            CliAgent::Codex
            | CliAgent::Antigravity
            | CliAgent::Copilot
            | CliAgent::Cursor
            | CliAgent::Kimi
            | CliAgent::OpenCode => {
                ralphy_agent_codex::read_quota(Path::new("codex"), &cwd, READ_LIMIT)
            }
        },
    );
    outln!("{line}");
    Ok(())
}

/// The line for `agent`, read at `now`. `read` is the read-out of an agent
/// that has one; `claude_version` is the version of `claude`, read just
/// before its read-out so a lock names the version that was locked (D12).
/// A failure gives its reason only, never text of the vendor's reply (D10).
fn quota_line(
    agent: CliAgent,
    now: Timestamp,
    claude_version: impl FnOnce() -> Option<String>,
    read: impl FnOnce() -> Result<QuotaReading, QuotaFailure>,
) -> String {
    let name = agent.cli_name();
    let version = match agent {
        CliAgent::Codex => None,
        CliAgent::Claude => claude_version(),
        CliAgent::Antigravity
        | CliAgent::Copilot
        | CliAgent::Cursor
        | CliAgent::Kimi
        | CliAgent::OpenCode => return json!({"status": "none", "agent": name}).to_string(),
    };
    let line = match read() {
        Ok(reading) => json!({"status": "ok", "agent": name, "limits": shown(reading, now)}),
        Err(QuotaFailure::Locked(reason)) => {
            json!({"status": "locked", "agent": name, "reason": reason, "version": version})
        }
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
