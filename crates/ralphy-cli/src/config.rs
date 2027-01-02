//! The `ralphy config` subcommand (ADR-0010): the per-repo
//! `.ralphy/settings.json`, whose keys are [`SUPPORTED_KEYS`].
//!
//! A run knob resolves as: the per-run flag, then `settings.json`, then a
//! hardcoded default ([`resolve`]). An effort reads the agent's own key, then
//! `claude.*_effort`, and Copilot clamps its level per model (#233). Grok Build has
//! no model key: `--model` is mandatory on that vendor, so it has no unset state.

use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Args, Subcommand};
use ralphy_agent_claude::ClaudeSettings;
use ralphy_core::{git, Settings, Workspace};

use crate::runlock;

mod resolve;
mod view;
mod write;

pub(crate) use resolve::{
    parse_branch_mode, parse_shared_effort, resolve_assignee, resolve_effort,
    resolve_opencode_model, resolve_optional_model, resolve_remote_control, resolve_str,
    resolve_switch, resolve_u64, DEFAULT_BASE_BRANCH,
};
#[cfg(test)]
use view::config_json;
pub(crate) use view::get;
pub(crate) use write::{set, unset};

#[derive(Args)]
#[command(after_long_help = supported_keys_help())]
pub(crate) struct ConfigArgs {
    /// Any folder inside the repo.
    #[arg(long, default_value = ".")]
    pub repo: PathBuf,

    #[command(subcommand)]
    pub command: ConfigCommand,
}

#[derive(Subcommand)]
pub(crate) enum ConfigCommand {
    /// Save a setting in `.ralphy/settings.json`.
    Set {
        /// The key to set, such as `base_branch`, `verify.command` (the command
        /// that checks an issue's work when the plan has no checks) or
        /// `claude.plan_model`. `ralphy config --help` lists every key.
        // verify.command: ADR-0011.
        key: String,
        /// The value to save.
        value: String,
    },
    /// Remove a setting from `.ralphy/settings.json`.
    Unset {
        /// The setting to remove.
        key: String,
    },
    /// Print every setting of this repo and its value.
    Get {
        /// Print one JSON object with every setting and its value (`null` when
        /// it is not set).
        #[arg(long)]
        json: bool,
    },
}

/// Dispatch a `config` subcommand.
pub(crate) fn run(args: ConfigArgs) -> Result<()> {
    let repo_root = git::resolve_toplevel(&args.repo)?;
    let ws = Workspace::new(&repo_root);
    match args.command {
        ConfigCommand::Set { key, value } => {
            // Mutate (ADR-0036 §2/§6): refuse while a run holds this repo's lock.
            runlock::guard_run_lock(&ws, "config set", runlock::pid_is_alive)?;
            set(&ws, &key, &value)
        }
        ConfigCommand::Unset { key } => {
            runlock::guard_run_lock(&ws, "config unset", runlock::pid_is_alive)?;
            unset(&ws, &key)
        }
        ConfigCommand::Get { json } => get(&ws, json),
    }
}

/// The single source of truth for every supported `config` key. `help`,
/// validation (`require_known_key`), and the `set`/`unset`/`get` handlers all
/// derive their key set from this registry so they never drift (a registry key
/// lacking a handler arm hits `unreachable!()`, caught by the coverage test).
/// Order matches the `supported_keys_help()` rendering and every `set`/`unset`/
/// `get` arm.
const SUPPORTED_KEYS: &[&str] = &[
    "opencode.model",
    "base_branch",
    "branch_mode",
    "remote_control",
    "queue.assignee",
    "queue.trust_all_comments",
    "verify.command",
    "verify.require_verify_gate",
    "verify.timeout_minutes",
    "idle_minutes",
    "files.encoding",
    "files.upload_max_mb",
    "runs.keep",
    "runs.agent_push_i_understand_the_risk",
    "worktree.allow_outside",
    "worktree.copy",
    "worktree.share",
    "events.url",
    "events.token",
    "claude.plan_model",
    "claude.plan_effort",
    "claude.default_exec_model",
    "claude.exec_effort",
    "claude.max_minutes_per_issue",
    "claude.console_name",
    "claude.console_classic_screen",
    "claude.console_context_limit",
    "claude.console_subagent_model",
    "claude.console_subagent_model_force",
    "claude.run_without_guard_proof_i_understand_the_risk",
    "copilot.plan_model",
    "copilot.exec_model",
    "copilot.plan_effort",
    "copilot.exec_effort",
    "copilot.allow_builtin_mcp_servers_i_understand_the_risk",
    "grok.allow_paid_usage",
    "grok.run_without_guard_proof_i_understand_the_risk",
    "antigravity.plan_model",
    "antigravity.exec_model",
    "antigravity.plan_effort",
    "antigravity.exec_effort",
    "antigravity.run_without_guard_proof_i_understand_the_risk",
    "antigravity.console_agent_workflow_i_understand_the_risk",
];

/// What the keys mean, after their list in `ralphy config --help`. Kept beside the
/// registry so `supported_keys_help()` is the one place the two are joined.
///
/// The decisions behind the keys: events ADR-0019, verify gate ADR-0011 and
/// ADR-0015, files.encoding ADR-0036, the Copilot MCP key ADR-0041 D7, the
/// Grok Build keys ADR-0114 D8 and D10.
const SUPPORTED_KEYS_NOTE: &str = "\
(events.url and events.token set where run events are sent. They are saved for \
each repo in ~/.ralphy (the URL in events.toml, the token in events.tokens), \
not in settings.json. A saved token goes only to the server it was saved for: \
save events.url first, and save the token again after you change the server. \
verify.command is the command that checks an issue's work when the plan has no \
checks. verify.require_verify_gate=true leaves an unchecked issue open for a \
person instead of closing it. \
verify.timeout_minutes is how many minutes the check may take (default 90). \
idle_minutes is how many minutes an agent may show no progress before a run stops \
it (default 20, or 45 for Claude in a terminal session; 0 turns this off). \
queue.trust_all_comments=true lets a run read every issue comment; by default \
it reads only comments from owners, members and collaborators. \
runs.keep is how many run folders a repo keeps (default 50; 0 keeps every folder). \
runs.agent_push_i_understand_the_risk=true lets the agent of a run \
push with git; by default Ralphy blocks it. \
worktree.allow_outside=true lets a worktree outside the repo folder be made and removed. \
worktree.copy lists the files and folders that Ralphy copies into each new worktree, \
and worktree.share the folders that it links there, such as node_modules. Git must \
ignore them. Separate the names with commas; for a name that has a comma, edit \
.ralphy/settings.json. \
files.encoding is the encoding the ADE uses for a file that is not UTF-8 \
or UTF-16, for example windows-1252 (the default) or shift_jis. \
files.upload_max_mb is the largest file the ADE may upload, in MB \
(default 25, at most 1024). \
The claude model defaults apply only to Claude; OpenCode's model is \
opencode.model. claude.plan_effort and claude.exec_effort set the effort of each \
phase for Claude, and for an agent with no effort of its own. Kimi and \
OpenCode ignore the effort; Antigravity uses it only with a model id that has no \
effort in its name. \
copilot.plan_model, copilot.exec_model, copilot.plan_effort and \
copilot.exec_effort set Copilot's model and effort for each phase. \
copilot.allow_builtin_mcp_servers_i_understand_the_risk=true gives Copilot back \
its built-in GitHub MCP server, which has your GitHub credentials and can open a \
pull request by itself. \
grok.allow_paid_usage=true lets a run go on with paid use after the Grok Build plan \
is used up, and the vendor charges your account. When off, the run stops at 100% of \
the plan, as at a limit. \
grok.run_without_guard_proof_i_understand_the_risk=true lets a Grok Build session \
go on when Ralphy cannot prove that its guard runs. Only `ralphy config set` on this \
machine can turn it on. \
claude.console_name=true starts a Claude console in the ADE with its \
console name as the session name, such as wb-fincal-1. Other Claude sessions \
use that name to send it messages. When off, Claude picks the name. \
claude.console_classic_screen=true starts a Claude console in the ADE in \
Claude's classic view, so the conversation stays in the console's text, with a \
scrollbar. When off, Claude follows its own settings. \
claude.console_context_limit is how many tokens the conversation of a Claude \
console in the ADE may hold before Claude makes it shorter, from 100000 to \
1000000. Claude does it about 33000 tokens before the limit. \
claude.console_subagent_model is the model of the subagents in a Claude console: \
haiku, sonnet, opus or fable. Claude can still ask for another model. \
claude.console_subagent_model_force=true runs every subagent on that model. \
claude.run_without_guard_proof_i_understand_the_risk=true lets a Claude session go \
on when Ralphy cannot prove that its hooks run, so the guard may not run. Each such \
session writes a warning to the run. Only `ralphy config set` on this machine can \
turn it on. \
antigravity.plan_model and antigravity.exec_model set the Antigravity model for \
each phase, as one word such as gemini-3.8-flash; antigravity.plan_effort and \
antigravity.exec_effort set its effort. \
antigravity.run_without_guard_proof_i_understand_the_risk=true lets an Antigravity \
session go on when Ralphy cannot prove that its hooks run, so the guard may not run. \
Only `ralphy config set` on this machine can turn it on. \
antigravity.console_agent_workflow_i_understand_the_risk=true lets the agent in an \
Antigravity console of the ADE switch branches, push and write pull requests. \
A run never allows it. It is set per repo in the ADE Settings or here.)";

/// Human-readable list of every supported `config` key, derived from
/// [`SUPPORTED_KEYS`] so it never drifts from the validated set: the end of
/// `ralphy config --help`.
fn supported_keys_help() -> String {
    format!(
        "Keys:\n  {}\n\n{SUPPORTED_KEYS_NOTE}",
        SUPPORTED_KEYS.join("\n  ")
    )
}

fn require_known_key(key: &str) -> Result<()> {
    if SUPPORTED_KEYS.contains(&key) {
        Ok(())
    } else {
        bail!("unknown config key '{key}' — run `ralphy config --help` to see every key")
    }
}

/// The persisted `claude.run_without_guard_proof_i_understand_the_risk` of
/// the repo at `repo`, for the one-shot Claude sessions. A file or section
/// that does not parse warns and reads as `false`, like a run does.
pub(crate) fn claude_guard_proof_waiver(repo: &std::path::Path) -> bool {
    let parsed = Settings::load(&Workspace::new(repo))
        .and_then(|s| s.agent_settings::<ClaudeSettings>(ClaudeSettings::SECTION));
    match parsed {
        Ok(c) => c.run_without_guard_proof_i_understand_the_risk,
        Err(e) => {
            tracing::warn!(error = %e, "unreadable claude settings — the hook proof stays on");
            false
        }
    }
}

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod set_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
