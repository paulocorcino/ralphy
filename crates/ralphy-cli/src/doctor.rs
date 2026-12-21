//! `ralphy doctor`: check this computer for the tools a run needs (ADR-0056
//! §12). This module owns that list: `ralphy init` reads its probes, and
//! `ralphy host add` reads `ralphy doctor --json` on the host.
//!
//! It checks presence only. A minimum version is added only after a measured
//! failure, with that failure in a comment.

use std::io::Write;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::Args;
use ralphy_daemon::agent_state::{state_source, StateSource};
use ralphy_daemon::telegram_state::{FleetTelegram, TelegramState};
use ralphy_proc_util::hook_form::HookCheck;
use serde::{Deserialize, Serialize};

use crate::init::Agent;

mod probe;
mod projects;
mod shell_env;
mod sign_in;
#[cfg(test)]
mod tests_cursor;
pub(crate) use probe::{agent_program, probe};
use probe::{daemon_fleet, daemon_repo_costs, probe_output};
#[cfg(test)]
use probe::{hook_command, parse_linger};
pub(crate) use probe::{post_to_daemon, read_daemon_json};
pub(crate) use projects::slow_disk_text;
use projects::{machine_project_lines, read_cost_lines, ProjectLine};
use shell_env::{shell_env_line, ShellEnvReply};
use sign_in::sign_in_line;

#[derive(Args)]
pub(crate) struct DoctorArgs {
    /// Print the result as JSON, for a program to read.
    #[arg(long)]
    json: bool,
}

/// The tools `doctor` checks. A closed set: a new tool changes every match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tool {
    Git,
    Gh,
    Python,
    Agent,
    /// Whether `agy` is signed in for Ralphy's root: a warning, never a failure.
    SignIn,
    Linger,
    /// Whether the hooks of an agent that gives its state through hooks run.
    Hooks,
    /// Whether this machine's daemon sends the Telegram message of a console
    /// that waits.
    Telegram,
    /// Whether the daemon read the operator's shell environment.
    ShellEnv,
    /// The container the daemon starts each console in.
    ContainerMode,
}

/// One line of the result: one tool, what was found, and how to fix it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolLine {
    pub tool: Tool,
    /// The program name, such as `git` or `claude`.
    pub name: String,
    pub ok: bool,
    /// A missing required tool makes `doctor` exit non-zero.
    pub required: bool,
    /// The first line of `<tool> --version`, when it answered.
    pub version: Option<String>,
    pub text: String,
    /// A command that fixes a missing tool.
    pub fix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DoctorReport {
    pub tools: Vec<ToolLine>,
    /// Warnings about projects, not tools: `missing_required` never counts them.
    #[serde(default)]
    pub projects: Vec<ProjectLine>,
}

impl DoctorReport {
    pub(crate) fn missing_required(&self) -> usize {
        self.tools.iter().filter(|t| t.required && !t.ok).count()
    }
}

/// What the probes found on this computer. A version is `Some` when the
/// program exists; the text inside is empty when `--version` did not answer.
#[derive(Debug, Clone, Default)]
pub(crate) struct MachineFacts {
    pub git: Option<String>,
    pub gh: Option<String>,
    pub gh_signed_in: bool,
    pub python: Option<String>,
    /// The agent CLIs found, in `Agent::ALL` order, with their versions.
    pub agents: Vec<(Agent, String)>,
    /// Whether `agy models` lists models in Ralphy's root; `None` without `agy`.
    pub antigravity_signed_in: Option<bool>,
    /// What the Cursor login checks say; `None` without `cursor-agent`.
    pub cursor_login: Option<ralphy_agent_cursor::CursorLogin>,
    /// `None` off Linux.
    pub linger: Option<LingerRead>,
    /// The hook check of each installed agent whose state comes from hooks.
    pub hooks: Vec<(Agent, HookCheck)>,
    /// The Telegram state of the daemon on this machine and of its peers;
    /// `None` when its config path could not be found.
    pub telegram: Option<FleetTelegram>,
    /// What the running daemon says of the shell environment; `None` when no
    /// daemon answers.
    pub shell_env: Option<ShellEnvReply>,
    /// The container mode the running daemon starts consoles in; `None` when
    /// no daemon answers.
    pub container_mode: Option<String>,
}

/// The lingering state read on Linux: `None` when it could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LingerRead(pub Option<bool>);

/// The lingering line, shared with the host check so both say the same thing.
pub(crate) fn linger_text(linger: Option<bool>) -> &'static str {
    match linger {
        Some(true) => "lingering is on: the daemon runs with no one signed in",
        Some(false) => "lingering is off: the daemon stops when you sign out",
        None => "could not read lingering: the daemon may stop when you sign out",
    }
}

fn version_text(version: &str) -> Option<String> {
    (!version.is_empty()).then(|| version.to_owned())
}

fn present(tool: Tool, name: &str, version: &str) -> ToolLine {
    ToolLine {
        tool,
        name: name.to_owned(),
        ok: true,
        required: true,
        version: version_text(version),
        text: if version.is_empty() {
            "found".to_owned()
        } else {
            version.to_owned()
        },
        fix: None,
    }
}

fn missing(tool: Tool, name: &str, text: &str, fix: Option<&str>) -> ToolLine {
    ToolLine {
        tool,
        name: name.to_owned(),
        ok: false,
        required: true,
        version: None,
        text: text.to_owned(),
        fix: fix.map(str::to_owned),
    }
}

fn git_line(facts: &MachineFacts, windows: bool) -> ToolLine {
    match &facts.git {
        Some(v) => present(Tool::Git, "git", v),
        None if windows => missing(
            Tool::Git,
            "git",
            "not found. Ralphy needs it for every project",
            Some("winget install --id Git.Git -e"),
        ),
        None => missing(
            Tool::Git,
            "git",
            "not found. Ralphy needs it for every project: install it with your package manager",
            None,
        ),
    }
}

fn gh_line(facts: &MachineFacts) -> ToolLine {
    match (&facts.gh, facts.gh_signed_in) {
        (Some(v), true) => present(Tool::Gh, "gh", v),
        (Some(v), false) => ToolLine {
            version: version_text(v),
            ..missing(
                Tool::Gh,
                "gh",
                "installed, but not signed in",
                Some("gh auth login"),
            )
        },
        (None, _) => missing(
            Tool::Gh,
            "gh",
            "not found. Install it from https://cli.github.com, then run `gh auth login`",
            None,
        ),
    }
}

fn python_line(facts: &MachineFacts) -> ToolLine {
    match &facts.python {
        Some(v) => present(Tool::Python, "python", v),
        None => missing(
            Tool::Python,
            "python",
            "not found as `python` or `python3`",
            None,
        ),
    }
}

fn agent_lines(facts: &MachineFacts) -> Vec<ToolLine> {
    if facts.agents.is_empty() {
        let names: Vec<&str> = Agent::ALL.iter().copied().map(Agent::cli_name).collect();
        return vec![missing(
            Tool::Agent,
            "agent CLI",
            &format!("none found. Install one of: {}", names.join(", ")),
            None,
        )];
    }
    facts
        .agents
        .iter()
        .map(|(agent, v)| present(Tool::Agent, agent.cli_name(), v))
        .collect()
}

/// Lingering keeps the daemon running after sign-out; it is worth a warning,
/// never a failure.
fn linger_line(linger: Option<bool>) -> ToolLine {
    ToolLine {
        tool: Tool::Linger,
        name: "lingering".to_owned(),
        ok: linger == Some(true),
        required: false,
        version: None,
        text: linger_text(linger).to_owned(),
        fix: (linger == Some(false)).then(|| "loginctl enable-linger".to_owned()),
    }
}

/// The state source of an agent, from the owner of that fact. The daemon names
/// its agents by the same CLI name.
fn source_of(agent: Agent) -> StateSource {
    ralphy_daemon::session::Agent::from_query(agent.cli_name())
        .map_or(StateSource::None, state_source)
}

/// Whether the state source of `agent` is a plugin the vendor loads, with no
/// command the doctor can run: its first line in each console shows that it
/// runs (ADR-0085 D9).
fn checked_by_first_line(agent: Agent) -> bool {
    match agent {
        Agent::OpenCode => true,
        Agent::Claude
        | Agent::Codex
        | Agent::Copilot
        | Agent::Cursor
        | Agent::Kimi
        | Agent::Antigravity => false,
    }
}

/// One line for an installed agent: whether its state hooks run. A hook
/// that fails is a warning, never a missing tool.
fn hook_line(facts: &MachineFacts, agent: Agent) -> ToolLine {
    let (ok, text) = match source_of(agent) {
        StateSource::Hooks if checked_by_first_line(agent) => (
            true,
            "a plugin; checked by its first line in each console".to_owned(),
        ),
        StateSource::Hooks => match facts.hooks.iter().find(|(a, _)| *a == agent) {
            Some((_, HookCheck::Ok)) => (
                true,
                "the hook command ran and wrote a status line".to_owned(),
            ),
            Some((_, HookCheck::Failed { cause })) => (false, cause.clone()),
            Some((_, HookCheck::NotChecked { reason })) => {
                (false, format!("not checked: {reason}"))
            }
            None => (false, "not checked: the check gave no result".to_owned()),
        },
        StateSource::None => (true, "no state source".to_owned()),
    };
    ToolLine {
        tool: Tool::Hooks,
        name: format!("{} hooks", agent.cli_name()),
        ok,
        required: false,
        version: None,
        text,
        fix: None,
    }
}

/// The Telegram lines: this daemon's, then one for each peer. They never
/// fail doctor: no bot at all is a choice. A bot that cannot send (no chat,
/// a broken file) is a warning with its fix, which is run on that machine.
fn telegram_lines(fleet: &FleetTelegram) -> Vec<ToolLine> {
    let own = state_line("telegram", &fleet.state, fleet.main_name.as_deref());
    let peers = fleet.peers.iter().map(|p| {
        let name = format!(
            "telegram on {}",
            peer_label(&p.peer.name, &p.peer.environment)
        );
        state_line(&name, &p.state, p.main_name.as_deref())
    });
    let silent = fleet.unanswered.iter().map(|p| ToolLine {
        tool: Tool::Telegram,
        name: format!("telegram on {}", peer_label(&p.name, &p.environment)),
        ok: true,
        required: false,
        version: None,
        text: "the daemon did not answer".to_owned(),
        fix: None,
    });
    std::iter::once(own).chain(peers).chain(silent).collect()
}

/// A peer as a line names it: its name, or its environment when it has none.
fn peer_label<'a>(name: &'a str, environment: &'a str) -> &'a str {
    if name.is_empty() {
        environment
    } else {
        name
    }
}

fn state_line(name: &str, state: &TelegramState, main_name: Option<&str>) -> ToolLine {
    let fault = state.is_fault();
    ToolLine {
        tool: Tool::Telegram,
        name: name.to_owned(),
        ok: !fault,
        required: false,
        version: None,
        text: state.text_naming(main_name),
        fix: fault.then(|| "ralphy telegram setup".to_owned()),
    }
}

/// The Cursor login line for an installed `cursor-agent`: a warning, never a failure.
fn cursor_login_line(facts: &MachineFacts) -> Option<ToolLine> {
    use ralphy_agent_cursor::CursorLogin;
    let login = facts.cursor_login?;
    let text = match login {
        CursorLogin::LoggedIn => "logged in",
        CursorLogin::LoggedOut => "not logged in",
        CursorLogin::NotAccepted => "the stored login is no longer accepted",
    };
    let ok = login == CursorLogin::LoggedIn;
    Some(ToolLine {
        tool: Tool::SignIn,
        name: "cursor login".to_owned(),
        ok,
        required: false,
        version: None,
        text: text.to_owned(),
        fix: (!ok).then(|| "agent login".to_owned()),
    })
}

fn container_mode_line(facts: &MachineFacts) -> ToolLine {
    ToolLine {
        tool: Tool::ContainerMode,
        name: "container mode".to_owned(),
        ok: true,
        required: false,
        version: None,
        text: facts
            .container_mode
            .as_deref()
            .unwrap_or("unknown")
            .to_owned(),
        fix: None,
    }
}

/// The result for `facts`, one line per tool, in a fixed order.
pub(crate) fn evaluate(facts: &MachineFacts, windows: bool) -> DoctorReport {
    let mut tools = vec![git_line(facts, windows), gh_line(facts), python_line(facts)];
    tools.extend(agent_lines(facts));
    tools.extend(sign_in_line(facts));
    tools.extend(cursor_login_line(facts));
    tools.extend(
        facts
            .agents
            .iter()
            .map(|(agent, _)| hook_line(facts, *agent)),
    );
    if let Some(LingerRead(linger)) = facts.linger {
        tools.push(linger_line(linger));
    }
    tools.extend(facts.telegram.iter().flat_map(telegram_lines));
    tools.extend(facts.shell_env.iter().filter_map(shell_env_line));
    tools.push(container_mode_line(facts));
    DoctorReport {
        tools,
        projects: Vec::new(),
    }
}

pub(crate) fn print_report(report: &DoctorReport, out: &mut impl Write) -> Result<()> {
    for line in &report.tools {
        let tag = match (line.ok, line.required) {
            (true, _) => "ok  ",
            (false, true) => "miss",
            (false, false) => "warn",
        };
        writeln!(out, "[{tag}] {}: {}", line.name, line.text)?;
        if let Some(fix) = &line.fix {
            writeln!(out, "       run: {fix}")?;
        }
    }
    for line in &report.projects {
        writeln!(out, "[{}] {}", line.note.tag(), line.text)?;
    }
    match report.missing_required() {
        0 => writeln!(out, "result: every required tool is here")?,
        n => writeln!(out, "result: {n} required tool(s) missing")?,
    }
    Ok(())
}

pub(crate) fn run(args: &DoctorArgs) -> Result<ExitCode> {
    let mut report = evaluate(&probe(), cfg!(windows));
    report.projects = machine_project_lines(&daemon_fleet());
    report
        .projects
        .extend(read_cost_lines(&daemon_repo_costs()));
    let mut stdout = std::io::stdout();
    if args.json {
        serde_json::to_writer(&mut stdout, &report)?;
        outln!();
    } else {
        print_report(&report, &mut stdout)?;
    }
    if report.missing_required() > 0 {
        // The report already says what is missing; an `Error:` line under it
        // would say it twice.
        stdout.flush().context("writing the report")?;
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

/// `gh auth status` exits 0 only when signed in.
pub(crate) fn gh_signed_in() -> bool {
    let mut cmd = std::process::Command::new("gh");
    cmd.args(["auth", "status"]);
    probe_output(cmd).is_some()
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_container_mode;
#[cfg(test)]
mod tests_shell_env;
