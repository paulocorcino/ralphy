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
        |agent| read_out(agent, &claude, &cwd),
    );
    outln!("{line}");
    Ok(())
}

/// The read-out of `agent`, or `None` for an agent that has none. EXHAUSTIVE
/// on purpose: a new agent does not compile until it has an arm (ADR-0040
/// Tier 3).
fn read_out(
    agent: CliAgent,
    claude: &Path,
    cwd: &Path,
) -> Option<Result<QuotaReading, QuotaFailure>> {
    match agent {
        CliAgent::Claude => Some(ralphy_agent_claude::read_quota(claude, cwd, READ_LIMIT)),
        CliAgent::Codex => Some(ralphy_agent_codex::read_quota(
            Path::new("codex"),
            cwd,
            READ_LIMIT,
        )),
        CliAgent::Antigravity => Some(read_antigravity(cwd)),
        CliAgent::Copilot => Some(read_copilot(cwd)),
        CliAgent::Grok => Some(read_grok(cwd)),
        CliAgent::Kimi | CliAgent::OpenCode => None,
    }
}

/// `agy` in the folder Ralphy owns for it, the same folder a run uses.
fn read_antigravity(cwd: &Path) -> Result<QuotaReading, QuotaFailure> {
    let program = ralphy_proc_util::antigravity::locate_agy().ok_or(QuotaFailure::NotInstalled)?;
    let root = ralphy_agent_antigravity::prepare_console_root().map_err(|e| {
        tracing::warn!("antigravity: the owned folder is not ready for the quota read: {e:#}");
        QuotaFailure::NoAnswer
    })?;
    ralphy_agent_antigravity::read_quota(&program, &root, cwd, READ_LIMIT)
}

fn read_copilot(cwd: &Path) -> Result<QuotaReading, QuotaFailure> {
    let program = ralphy_proc_util::locate_program("copilot").ok_or(QuotaFailure::NotInstalled)?;
    ralphy_agent_copilot::read_quota(&program, cwd, READ_LIMIT)
}

fn read_grok(cwd: &Path) -> Result<QuotaReading, QuotaFailure> {
    let program = ralphy_proc_util::grok::locate_grok().ok_or(QuotaFailure::NotInstalled)?;
    ralphy_agent_grok::read_quota(&program, cwd, READ_LIMIT)
}

/// The line for `agent`, read at `now`; `read` is the read-out of an agent.
/// `claude_version` is the version of `claude`, read just before its
/// read-out so a lock names the version that was locked (D12).
/// A failure gives its reason only, never text of the vendor's reply (D10).
fn quota_line(
    agent: CliAgent,
    now: Timestamp,
    claude_version: impl FnOnce() -> Option<String>,
    read: impl FnOnce(CliAgent) -> Option<Result<QuotaReading, QuotaFailure>>,
) -> String {
    let name = agent.cli_name();
    let version = match agent {
        CliAgent::Claude => claude_version(),
        CliAgent::Codex
        | CliAgent::Antigravity
        | CliAgent::Copilot
        | CliAgent::Grok
        | CliAgent::Kimi
        | CliAgent::OpenCode => None,
    };
    let line = match read(agent) {
        None => json!({"status": "none", "agent": name}),
        // A Copilot account with no limited entry has no plan quota to show.
        Some(Ok(reading)) if agent == CliAgent::Copilot && reading.limits.is_empty() => {
            json!({"status": "none", "agent": name})
        }
        Some(Ok(reading)) => {
            json!({"status": "ok", "agent": name, "limits": shown(reading, now)})
        }
        Some(Err(QuotaFailure::Locked(reason))) => {
            json!({"status": "locked", "agent": name, "reason": reason, "version": version})
        }
        Some(Err(reason)) => json!({"status": "failed", "agent": name, "reason": reason}),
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
