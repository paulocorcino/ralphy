use crate::WRITE_TO_STRING;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Stdio;

use ralphy_adapter_support::resolve_program;
use ralphy_agent_cursor::CursorLogin;
use ralphy_core::git;

pub(crate) use crate::cli::CliAgent as Agent;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent probe of the machine, not a state"
)]
pub(crate) struct EnvFindings {
    pub git: bool,
    pub python: bool,
    pub gh_authenticated: bool,
    pub github_remote: bool,
    pub agents_present: Vec<Agent>,
    pub agents_logged_in: Vec<Agent>,
    /// Why an installed Cursor cannot be used, when the cause is not a sign-out.
    pub cursor_note: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HardFail {
    MissingGit,
    MissingPython,
    GhNotAuthenticated,
    NoGithubRemote,
    NoAgentCli,
    NoAgentLoggedIn,
}

/// Pure gate evaluation: returns all hard failures given the environment findings.
/// The agent-login rule fires only when ≥1 agent is present.
pub(crate) fn evaluate_gate(f: &EnvFindings) -> Vec<HardFail> {
    let mut fails = Vec::new();
    // FIRST on purpose: git is a hard requirement whose absence otherwise
    // surfaces as `NoGithubRemote` (git::origin_url fails ⇒ github_remote() is
    // false), so name the root cause ahead of the symptom it masquerades as.
    if !f.git {
        fails.push(HardFail::MissingGit);
    }

    if !f.python {
        fails.push(HardFail::MissingPython);
    }

    if !f.gh_authenticated {
        fails.push(HardFail::GhNotAuthenticated);
    }

    if !f.github_remote {
        fails.push(HardFail::NoGithubRemote);
    }

    if f.agents_present.is_empty() {
        fails.push(HardFail::NoAgentCli);
    } else if f.agents_logged_in.is_empty() {
        fails.push(HardFail::NoAgentLoggedIn);
    }

    fails
}

/// Pure report formatter. Produces a human-readable string with one line per
/// check and a summary. The substrings `"<name>: logged in"` and
/// `"<name>: not logged in"` are guaranteed for present agents so tests can
/// assert them literally.
pub(crate) fn format_report(f: &EnvFindings, fails: &[HardFail]) -> String {
    let mut out = tool_lines(f);
    out.push_str("agents:\n");
    for agent in &Agent::ALL {
        let (name, status) = (agent.cli_name(), agent_status(f, *agent));
        writeln!(out, "  {name}: {status}").expect(WRITE_TO_STRING);
    }
    out.push_str(&notes(f));
    out.push_str(&result_line(fails));
    out
}

/// The line of each tool the gate checks, padded to one column.
fn tool_lines(f: &EnvFindings) -> String {
    let git = if f.git { "ok" } else { "MISSING" };
    let py = if f.python { "ok" } else { "MISSING" };
    let gh = if f.gh_authenticated {
        "ok"
    } else {
        "NOT AUTHENTICATED"
    };
    let remote = if f.github_remote {
        "ok"
    } else {
        "NO GITHUB REMOTE"
    };
    format!(
        "git:           {git}\npython:        {py}\ngh auth:       {gh}\ngithub remote: {remote}\n"
    )
}

/// What the report says of one agent: `absent`, `logged in` or `not logged in`.
fn agent_status(f: &EnvFindings, agent: Agent) -> &'static str {
    if !f.agents_present.contains(&agent) {
        "absent"
    } else if f.agents_logged_in.contains(&agent) {
        "logged in"
    } else {
        "not logged in"
    }
}

/// The notes that explain a cost or a missing tool; empty when there is none.
fn notes(f: &EnvFindings) -> String {
    let mut out = String::new();
    if let Some(note) = f.cursor_note {
        writeln!(out, "note: {note}").expect(WRITE_TO_STRING);
    }
    // git backs every branch/commit/tag/undo; when it is missing its absence
    // would otherwise read as `NO GITHUB REMOTE`. Point Windows operators at Git
    // for Windows, which also provides the git-bash shell #291 pins SHELL to.
    if !f.git {
        out.push_str(
            "note: git is required — ralphy shells to the git CLI to branch, commit, tag, and \
             undo. install it from https://git-scm.com/download/win on Windows (Git for Windows \
             also provides the git-bash shell ralphy uses), or your package manager on \
             Linux/macOS\n",
        );
    }
    out
}

/// The last line of the report: all checks passed, or how many blockers.
fn result_line(fails: &[HardFail]) -> String {
    match fails.len() {
        0 => "result: all checks passed\n".to_owned(),
        blockers => format!("result: {blockers} blocker(s)\n"),
    }
}

pub(crate) fn github_remote(repo: &Path) -> bool {
    git::origin_url(repo).is_some_and(|url| url.contains("github.com"))
}

/// The tool findings come from `doctor`, which owns the tool list; the remote
/// and the agent logins are the repo-level checks only `init` makes.
pub(crate) fn findings_from(machine: &crate::doctor::MachineFacts, repo: &Path) -> EnvFindings {
    let agents_present: Vec<Agent> = machine.agents.iter().map(|(a, _)| *a).collect();
    let agents_logged_in = agents_present
        .iter()
        .copied()
        .filter(|a| match (*a, machine.cursor_login) {
            (Agent::Cursor, state) => state.is_some_and(cursor_logged_in),
            (other, _) => agent_logged_in(other),
        })
        .collect();
    EnvFindings {
        git: machine.git.is_some(),
        python: machine.python.is_some(),
        gh_authenticated: machine.gh_signed_in,
        github_remote: github_remote(repo),
        agents_present,
        agents_logged_in,
        cursor_note: machine.cursor_login.and_then(cursor_note),
    }
}

/// The Copilot login verdict, split out from the spawning probe so the mapping
/// itself is testable: a catalog came back ⇒ the operator is logged in AND the
/// account may pin a model. An `Err` carries `COPILOT_CATALOG_ERROR_MSG` (or the
/// billed-probe refusal); the gate reports only the boolean, and the message is
/// surfaced by the report the operator reads.
fn copilot_logged_in(probe: &anyhow::Result<ralphy_agent_copilot::CopilotCatalog>) -> bool {
    probe.is_ok()
}

/// The Cursor login verdict, split out from the spawning probe so the mapping is
/// testable. The probe answers from `status --format json`'s `isAuthenticated`
/// and the server's `models` listing (ADR-0042 D8) — **never from the exit code,
/// which is 0 while logged out**, so this arm must not fall through to the shared
/// `status().success()` tail.
fn cursor_logged_in(state: CursorLogin) -> bool {
    state == CursorLogin::LoggedIn
}

/// The note of a Cursor that a login does not explain.
fn cursor_note(state: CursorLogin) -> Option<&'static str> {
    match state {
        CursorLogin::LoggedIn | CursorLogin::LoggedOut => None,
        CursorLogin::NotAccepted => Some(ralphy_agent_cursor::CURSOR_LOGIN_NOT_ACCEPTED_MSG),
        CursorLogin::GrokBuild => Some(ralphy_proc_util::cursor::GROK_BUILD_MSG),
    }
}

/// The program the login probe spawns: `OpenCode` through its shared locator.
fn login_probe_program(a: Agent) -> std::ffi::OsString {
    match a {
        Agent::OpenCode => ralphy_proc_util::opencode::opencode_program(),
        Agent::Claude
        | Agent::Codex
        | Agent::Copilot
        | Agent::Cursor
        | Agent::Antigravity
        | Agent::Kimi => resolve_program(a.cli_name()),
    }
}

pub(crate) fn agent_logged_in(a: Agent) -> bool {
    let hello = "hello";
    // Built up front for the arms that fall through to the shared
    // `status().success()` tail. The two early-returning arms below (Copilot,
    // Cursor) never touch it — Cursor in particular could not use it, since
    // `a.cli_name()` is not its binary name (ADR-0042 D14).
    let mut cmd = std::process::Command::new(login_probe_program(a));
    match a {
        Agent::Claude => {
            cmd.args(["-p", hello]);
        }

        Agent::Codex => {
            cmd.args(["exec", hello]);
            cmd.env_remove("OPENAI_API_KEY");
        }

        // The only arm that returns instead of falling through to the shared
        // `status().success()` tail: the catalog probe is judged by the CAPI log
        // line it leaves, never by the exit status, which has been observed as both
        // 0 and 1 for the very same intended model-selection failure — an exit-code
        // gate would report every Copilot operator logged in on one of those hosts.
        // The probe also costs no model call, unlike the `-p hello` it replaces, and
        // still scrubs the three token vars (ADR-0041 D8: an ambient token would
        // authenticate the child and make a logged-out operator look logged in) —
        // that now happens inside `fetch_catalog`.
        Agent::Copilot => return copilot_logged_in(&ralphy_agent_copilot::fetch_catalog()),

        // The second early return, for the opposite reason to Copilot's: Cursor
        // answers authentication free and machine-readably, and its `status` verb
        // exits **0 while logged out** (ADR-0042 D8). Falling through to the shared
        // exit-status tail would report every logged-out Cursor operator as logged
        // in — the precise failure this arm exists to avoid.
        Agent::Cursor => return cursor_logged_in(ralphy_agent_cursor::probe_cursor_login_state()),

        // `agy models` in the owned root lists models only when signed in, and
        // costs no model call (ADR-0086 D7).
        Agent::Antigravity => return ralphy_agent_antigravity::probe_antigravity_login(),

        Agent::Kimi => {
            // The kimi-code 0.28 headless contract (ADR-0028 D5), same argv shape the
            // adapter builds: `hello` is the VALUE of `-p`, never a positional word.
            // Logged-out → non-zero exit with an `auth.login_required` line;
            // logged-in → exit 0. The env is inherited untouched.
            cmd.args([
                "-p",
                hello,
                "--output-format",
                "stream-json",
                "-m",
                "kimi-code/k3",
            ]);
        }

        Agent::OpenCode => {
            cmd.args(["run", hello]);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests;
