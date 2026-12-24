//! The probes: what programs this computer has, found by running them.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_adapter_support::{find_program, locate_program, run_headless};
use ralphy_daemon::agent_state::StateSource;
use ralphy_daemon::telegram_state::{self, FleetTelegram};
use ralphy_proc_util::hook_form::{self, HookCheck};
use ralphy_proc_util::opencode::{read_opencode_version, OpenCodeVersion, OpenCodeVersionError};

use super::projects::{FleetReply, FleetRow, RepoCostRow};
use super::shell_env::ShellEnvReply;
use super::{gh_signed_in, source_of, LingerRead, MachineFacts};
use crate::init::Agent;

/// Run every probe on this computer. The probes are independent and each one
/// starts a program, so they run at the same time.
pub(crate) fn probe() -> MachineFacts {
    let version = |p: Option<PathBuf>| p.map(|p| version_of(&p));
    std::thread::scope(|scope| {
        let git = scope.spawn(|| version(on_path("git")));
        let gh = scope.spawn(|| version(on_path("gh")));
        let signed_in = scope.spawn(gh_signed_in);
        let python = scope.spawn(|| version(on_path("python").or_else(|| on_path("python3"))));
        let agents: Vec<_> = Agent::ALL
            .iter()
            .map(|a| scope.spawn(move || agent_program(*a).map(|p| (*a, agent_version(*a, &p)))))
            .collect();
        let agy_signed_in = scope.spawn(|| {
            agent_program(Agent::Antigravity)
                .map(|_| ralphy_agent_antigravity::probe_antigravity_login())
        });
        let cursor_login = scope.spawn(|| {
            agent_program(Agent::Cursor).map(|_| ralphy_agent_cursor::probe_cursor_login_state())
        });
        let hooks: Vec<_> = Agent::ALL
            .iter()
            .filter(|a| source_of(**a) == StateSource::Hooks)
            .map(|a| scope.spawn(move || hook_probe(*a)))
            .collect();
        let running = scope.spawn(daemon_telegram);
        let shell_env = scope.spawn(daemon_shell_env);
        let container = scope.spawn(container_mode);
        let sealing = scope.spawn(super::sealing::probe);
        let linger = linger();
        // A probe thread only runs a program and reads its output; a panic in
        // one is a bug in that code, not a fact about the computer.
        let join = "a doctor probe does not panic";
        // The running daemon knows whether a main daemon sends for it; with
        // no daemon, the config it would read says it all.
        let telegram = running.join().expect(join).or_else(|| {
            telegram_state::config_path()
                .ok()
                .map(|path| FleetTelegram::alone(telegram_state::state_at(&path)))
        });
        MachineFacts {
            git: git.join().expect(join),
            gh: gh.join().expect(join),
            gh_signed_in: signed_in.join().expect(join),
            python: python.join().expect(join),
            agents: agents
                .into_iter()
                .filter_map(|h| h.join().expect(join))
                .collect(),
            antigravity_signed_in: agy_signed_in.join().expect(join),
            cursor_login: cursor_login.join().expect(join),
            linger,
            hooks: hooks
                .into_iter()
                .filter_map(|h| h.join().expect(join))
                .collect(),
            telegram,
            shell_env: shell_env.join().expect(join),
            container_mode: container.join().expect(join),
            sealing: sealing.join().expect(join),
        }
    })
}

/// How long `doctor` waits for the daemon of this machine.
const DAEMON_TIMEOUT: Duration = Duration::from_secs(3);

/// How long `doctor` waits for the Telegram state of the local fleet: the
/// daemon asks its peers first, each for at most `PEER_TIMEOUT`.
const FLEET_TIMEOUT: Duration = Duration::from_secs(
    DAEMON_TIMEOUT.as_secs() + ralphy_daemon::peer::client::PEER_TIMEOUT.as_secs(),
);

/// The port of the daemon of this machine, when it answers.
pub(super) fn running_daemon_port() -> Option<u16> {
    let store = ralphy_daemon::auth::store_dir().ok()?;
    let port = crate::daemon::daemon_port(&store);
    if !crate::daemon::describe::answers(&store, port) {
        return None;
    }
    Some(port)
}

/// The Telegram state of the daemon that runs on this machine and of its
/// peers, from the daemon (`GET /api/telegram`); `None` when no daemon
/// answers.
fn daemon_telegram() -> Option<FleetTelegram> {
    let port = running_daemon_port()?;
    match read_daemon_telegram(port) {
        Ok(state) => Some(state),
        Err(e) => {
            tracing::debug!(
                error = %format!("{e:#}"),
                "could not read the daemon's Telegram state"
            );
            None
        }
    }
}

fn read_daemon_telegram(port: u16) -> Result<FleetTelegram> {
    read_daemon_json(port, "/api/telegram", FLEET_TIMEOUT).context("reading the Telegram state")
}

/// The shell environment state of the daemon that runs on this machine, from
/// the daemon (`GET /api/shell-env`); `None` when no daemon answers.
fn daemon_shell_env() -> Option<ShellEnvReply> {
    let port = running_daemon_port()?;
    match read_daemon_json(port, "/api/shell-env", DAEMON_TIMEOUT) {
        Ok(reply) => Some(reply),
        Err(e) => {
            tracing::debug!(
                error = %format!("{e:#}"),
                "could not read the daemon's shell environment state"
            );
            None
        }
    }
}

/// The container mode of the running daemon (`GET /api/consoles`): `none`
/// when it starts consoles in no container; `None` when no daemon answers.
pub(super) fn container_mode() -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Reply {
        mode: Option<String>,
    }
    let port = running_daemon_port()?;
    match read_daemon_json::<Reply>(port, "/api/consoles", DAEMON_TIMEOUT) {
        Ok(reply) => Some(reply.mode.unwrap_or_else(|| "none".to_owned())),
        Err(e) => {
            tracing::debug!(error = %format!("{e:#}"), "could not read the container mode");
            None
        }
    }
}

/// The rows of the fleet, from the running daemon (`GET /api/fleet`). None
/// when no daemon answers in time.
pub(super) fn daemon_fleet() -> Vec<FleetRow> {
    let Some(port) = running_daemon_port() else {
        return Vec::new();
    };
    match read_daemon_json::<FleetReply>(port, "/api/fleet", FLEET_TIMEOUT) {
        Ok(reply) => reply.repos,
        Err(e) => {
            tracing::debug!(error = %format!("{e:#}"), "could not read the fleet");
            Vec::new()
        }
    }
}

/// The read cost of each repo, from the running daemon (`GET /api/repos`).
/// None when no daemon answers in time.
pub(super) fn daemon_repo_costs() -> Vec<RepoCostRow> {
    let Some(port) = running_daemon_port() else {
        return Vec::new();
    };
    match read_daemon_json::<Vec<RepoCostRow>>(port, "/api/repos", DAEMON_TIMEOUT) {
        Ok(rows) => rows,
        Err(e) => {
            tracing::debug!(error = %format!("{e:#}"), "could not read the repo list");
            Vec::new()
        }
    }
}

/// `GET path` on the daemon at `port` with its token, read as JSON.
pub(crate) fn read_daemon_json<T: serde::de::DeserializeOwned>(
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<T> {
    let mut req = local_agent(timeout).get(&format!("http://127.0.0.1:{port}{path}"));
    if let Some(token) = ralphy_daemon::auth::effective_token()?.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let mut resp = req
        .call()
        .with_context(|| format!("asking the daemon for {path}"))?;
    let status = resp.status().as_u16();
    if status != 200 {
        anyhow::bail!("the daemon answered {status}");
    }
    resp.body_mut().read_json().context("reading the reply")
}

/// `POST path` on the daemon at `port` with its token and no body: the status
/// and the text of the reply.
pub(crate) fn post_to_daemon(port: u16, path: &str, timeout: Duration) -> Result<(u16, String)> {
    let mut req = local_agent(timeout).post(&format!("http://127.0.0.1:{port}{path}"));
    if let Some(token) = ralphy_daemon::auth::effective_token()?.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let mut resp = req.send_empty().context("asking the daemon to act")?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string();
    Ok((status, text.context("reading the reply")?))
}

/// The HTTP client for the daemon of this computer: a refusal is a status,
/// not an error.
fn local_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into()
}

/// Run the hook command of `agent` as a console of the daemon would get it,
/// so the check answers for the command a console gets. `None` when the
/// agent is not installed or gives no state through hooks.
fn hook_probe(agent: Agent) -> Option<(Agent, HookCheck)> {
    let cli = agent_program(agent)?;
    let hook = hook_command(agent, &cli)?;
    // A `disableAllHooks` file of Claude Code says nothing about Codex.
    let home = (agent == Agent::Claude)
        .then(ralphy_proc_util::home_dir)
        .flatten();
    Some((
        agent,
        hook_form::check(&hook, hook_form::CHECK_LIMIT, home.as_deref()),
    ))
}

/// The hook command a console of `agent` gets, whose program is `cli`: for
/// Claude the same command as `agent_state::run_start_check`; for Codex the
/// program and the arguments its inline hooks run; for Copilot those its
/// plugin runs. `None` for an agent that
/// gives no state through hooks, or whose source is a plugin with no command.
pub(super) fn hook_command(agent: Agent, cli: &Path) -> Option<hook_form::HookCommand> {
    match agent {
        Agent::Claude => Some(ralphy_daemon::agent_state::console_hook(cli)),
        Agent::Codex => Some(ralphy_daemon::agent_state::codex_check_hook()),
        Agent::Antigravity => ralphy_proc_util::exe::running_exe()
            .ok()
            .map(|exe| ralphy_proc_util::antigravity::check_hook(&exe)),
        Agent::Copilot => Some(ralphy_daemon::agent_state::copilot_check_hook()),
        Agent::Kimi => Some(ralphy_proc_util::kimi::check_hook(&PathBuf::from(
            ralphy_daemon::dispatch::ralphy_exe(),
        ))),
        Agent::Cursor | Agent::OpenCode => None,
    }
}

fn on_path(name: &str) -> Option<PathBuf> {
    find_program(name, std::env::var_os("PATH"), std::env::var_os("PATHEXT"))
}

/// How long one probe may run. `doctor` runs on a host over ssh and before
/// `init`, so a CLI that waits for input or for the network must not hold it.
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// Run `cmd` with no input, killed after [`PROBE_TIMEOUT`]. `None` when it
/// did not start, timed out, or failed; else what it printed.
pub(super) fn probe_output(mut cmd: std::process::Command) -> Option<String> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = match run_headless(cmd, "", PROBE_TIMEOUT) {
        Ok(out) => out,
        Err(e) => {
            tracing::debug!(error = %e, %program, "probe did not start");
            return None;
        }
    };
    if out.timed_out {
        tracing::debug!(%program, "probe timed out");
    }
    out.exit
        .is_some_and(|status| status.success())
        .then_some(out.stdout)
}

/// The version text of `agent`. `OpenCode` goes through the one reader of its
/// version; the others print the first line of `--version`.
fn agent_version(agent: Agent, program: &Path) -> String {
    match agent {
        Agent::OpenCode => opencode_version_text(read_opencode_version(program)),
        Agent::Claude
        | Agent::Codex
        | Agent::Copilot
        | Agent::Cursor
        | Agent::Kimi
        | Agent::Antigravity => version_of(program),
    }
}

/// The text of an `OpenCode` version: its number, or the refusal that says
/// the version is not supported. Empty when the version could not be read.
pub(super) fn opencode_version_text(read: Result<OpenCodeVersion, OpenCodeVersionError>) -> String {
    match read {
        Ok(version) => version.text,
        Err(refused @ OpenCodeVersionError::Unsupported { .. }) => refused.to_string(),
        Err(OpenCodeVersionError::Unreadable { .. }) => String::new(),
    }
}

/// The first non-empty line `<program> --version` prints, or an empty string.
fn version_of(program: &Path) -> String {
    let mut cmd = std::process::Command::new(program);
    cmd.arg("--version");
    probe_output(cmd)
        .and_then(|stdout| {
            stdout
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

// Each CLI resolves through the same locator the adapters spawn through, so a
// CLI under `~/.local/bin` but off `PATH` is found, as a run would find it.
pub(crate) fn agent_program(a: Agent) -> Option<PathBuf> {
    match a {
        // Cursor installs as `cursor-agent` or `agent`, not as its selector
        // (ADR-0042 D14).
        Agent::Cursor => ralphy_agent_cursor::locate_cursor(),
        // The binary is `agy`, found by the adapter's locator (ADR-0086 D17).
        Agent::Antigravity => ralphy_proc_util::antigravity::locate_agy(),
        // Also found in its installer folder, `~/.opencode/bin`.
        Agent::OpenCode => ralphy_proc_util::opencode::locate_opencode(),
        Agent::Claude | Agent::Codex | Agent::Copilot | Agent::Kimi => locate_program(a.cli_name()),
    }
}

#[cfg(target_os = "linux")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "one signature across systems: the others have no linger to read"
)]
fn linger() -> Option<LingerRead> {
    let Some(user) = std::env::var("USER").ok().filter(|u| !u.is_empty()) else {
        return Some(LingerRead(None));
    };
    let out = std::process::Command::new("loginctl")
        .args(["show-user", &user, "--property=Linger"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    Some(LingerRead(match out {
        Ok(o) => parse_linger(&String::from_utf8_lossy(&o.stdout)),
        Err(e) => {
            tracing::debug!(error = %e, "loginctl is not available");
            None
        }
    }))
}

#[cfg(not(target_os = "linux"))]
fn linger() -> Option<LingerRead> {
    None
}

/// `loginctl show-user <user> --property=Linger` prints `Linger=yes` or `no`.
#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_linger(text: &str) -> Option<bool> {
    text.lines().find_map(|l| match l.trim() {
        "Linger=yes" => Some(true),
        "Linger=no" => Some(false),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{evaluate, print_report, MachineFacts};
    use super::*;

    // pin: doctor reads the OpenCode version through the one reader —
    // agent_version spawns the real CLI, so no test can run it.
    #[test]
    fn doctor_reads_the_opencode_version_through_proc_util() {
        let body: String = include_str!("probe.rs").split_whitespace().collect();
        let wanted = concat!(
            "Agent::OpenCode=>",
            "opencode_version_text(read_opencode_version(program))"
        );
        assert!(
            body.contains(wanted),
            "the OpenCode version must come from the one reader"
        );
    }

    #[test]
    fn doctor_shows_a_refused_opencode_version() {
        let text = opencode_version_text(Err(OpenCodeVersionError::Unsupported {
            text: "3.0.0".to_owned(),
        }));
        let facts = MachineFacts {
            agents: vec![(Agent::OpenCode, text)],
            ..MachineFacts::default()
        };
        let mut out = Vec::new();
        print_report(&evaluate(&facts, false), &mut out).expect("printing");
        let out = String::from_utf8(out).expect("utf-8");
        let row = out.lines().find(|l| l.contains("opencode:")).expect(&out);
        assert!(
            row.contains("3.0.0") && row.contains("not supported"),
            "{row}"
        );
    }
}
