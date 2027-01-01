//! What to launch: the vendor-neutral [`SessionSpec`], the [`Agent`] roster
//! and the per-vendor/console launch specs resolved from a repo.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use ralphy_proc_util::opencode::{OpenCodeMajor, OpenCodeVersion, OpenCodeVersionError};

/// The 2.x flag that makes the console start its own server instead of joining the
/// operator's shared service.
const OPENCODE_STANDALONE: &str = "--standalone";

mod antigravity;
mod claude;
mod claude_limits;
mod console;
mod kimi;
mod naming;
use claude::add_claude_launch;
#[cfg(test)]
use claude::claude_console_classic_screen;
pub use claude::{claude_console_named, continue_conversation};
pub(crate) use console::fixed_spec;
#[cfg(test)]
use console::shell_command_args;
pub use console::{console_cwd, console_spec, peer_console_launcher, peer_console_spec};
pub use naming::console_name;

/// A program-neutral description of what to launch inside the PTY. Program +
/// args are already resolved (no agent knowledge), so `Session::spawn` is
/// testable against any helper bin.
pub struct SessionSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub rows: u16,
    pub cols: u16,
    /// Extra environment for the child, applied on the spawn path ONLY
    /// ([`super::Session::spawn`]), so no other construction site may skip it.
    pub env: Vec<(OsString, OsString)>,
    /// The display name this child announces itself under, when the vendor has
    /// somewhere to announce it. An OPAQUE label here — which flag carries it is
    /// [`spec_for`]'s business, so this struct stays program-neutral — and the
    /// same string is copied onto [`super::SessionInfo`] so the shell can show the
    /// operator the name other sessions address this console by.
    pub name: Option<String>,
    /// The agent-state files this console's hooks use (ADR-0059 §5), when
    /// the vendor has hooks and the daemon wrote them: the session tails the
    /// status file and removes both with the session. `None` for every other
    /// child.
    pub status: Option<crate::agent_state::StatusFiles>,
    /// Why the console's agent state is not reported, when the launch gives
    /// it no state source on purpose: the console shows this reason from its
    /// start, and it is not an attention request. `None` for every other
    /// child.
    pub unreported_reason: Option<String>,
    /// Bytes the console shows before the child's first output; `None` for most consoles.
    pub start_notice: Option<String>,
    /// The vendor conversation this launch opens, when Ralphy can continue
    /// that vendor's conversation later (ADR-0083 D7, D22).
    pub conversation: Option<LaunchConversation>,
}

/// The vendor conversation a launch opens (ADR-0083 D22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchConversation {
    pub id: String,
    /// The conversation exists already: the launch continues it.
    pub continued: bool,
}

impl std::fmt::Debug for SessionSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionSpec")
            .field("program", &self.program)
            .field("cwd", &self.cwd)
            .field("rows", &self.rows)
            .field("cols", &self.cols)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The agents the launcher can start. Maps to a concrete program via
/// [`spec_for`]; the bare interactive launch (no extra args) is what opens each
/// vendor's TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Antigravity,
    Claude,
    Codex,
    Copilot,
    Cursor,
    Kimi,
    OpenCode,
}

impl Agent {
    /// Every launchable vendor. The anti-drift tests (the workbench trio, the
    /// usage-store resolvers) enumerate the daemon's vendors from here, so a
    /// new variant reds them instead of passing silently.
    pub const ALL: [Agent; 7] = [
        Agent::Antigravity,
        Agent::Claude,
        Agent::Codex,
        Agent::Copilot,
        Agent::Cursor,
        Agent::Kimi,
        Agent::OpenCode,
    ];

    /// Parse the `agent=` query value. Unknown values yield `None` so the route
    /// can reject them rather than launching a surprise program.
    pub fn from_query(value: &str) -> Option<Agent> {
        match value {
            "antigravity" => Some(Agent::Antigravity),
            "claude" => Some(Agent::Claude),
            "codex" => Some(Agent::Codex),
            "copilot" => Some(Agent::Copilot),
            "cursor" => Some(Agent::Cursor),
            "kimi" => Some(Agent::Kimi),
            "opencode" => Some(Agent::OpenCode),
            _ => None,
        }
    }

    /// Whether a console of this agent can continue its conversation after
    /// its process ends: only an agent whose CLI was measured (ADR-0083 D7,
    /// as changed on 2026-12-22 and 2027-01-01).
    pub fn can_continue(self) -> bool {
        match self {
            Agent::Claude
            | Agent::Antigravity
            | Agent::OpenCode
            | Agent::Codex
            | Agent::Copilot => true,
            Agent::Cursor | Agent::Kimi => false,
        }
    }

    /// How the CLI resumes a conversation by its id, for an agent that gets
    /// no id at launch (ADR-0083, amendments of 2026-12-22 and 2027-01-01).
    fn resume_form(self) -> Option<Resume> {
        match self {
            Agent::Antigravity => Some(Resume::Flag("--conversation")),
            Agent::OpenCode => Some(Resume::Flag("--session")),
            Agent::Copilot => Some(Resume::Flag("--resume")),
            Agent::Codex => Some(Resume::Subcommand("resume")),
            Agent::Claude | Agent::Cursor | Agent::Kimi => None,
        }
    }

    /// The program name to resolve on `PATH` for this agent.
    fn program_name(self) -> &'static str {
        match self {
            Agent::Antigravity => "agy",
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            // The GitHub Copilot CLI ships as `copilot`, the same name the
            // adapter resolves for its headless calls (ADR-0041).
            Agent::Copilot => "copilot",
            // Cursor ships one binary under two names (`cursor-agent`, `agent`)
            // across three install roots and is on `PATH` under NEITHER
            // (ADR-0042 D14) — so this name is only the fallback that makes a
            // spawn failure legible; [`Agent::resolve_program`] does the real work.
            Agent::Cursor => "cursor-agent",
            // `kimi-code` ships its binary as `kimi` — the same name the adapter
            // resolves for its headless calls (ADR-0028 D5).
            Agent::Kimi => "kimi",
            Agent::OpenCode => "opencode",
        }
    }

    /// What a `Command` should be constructed with. Antigravity, Cursor and
    /// `OpenCode` have their own locators, shared with the run path so detection
    /// and execution cannot disagree (ADR-0042 D14/D19); every other vendor is
    /// found on `PATH` (plus the `~/.local/bin` fallback).
    pub fn locate_program(self) -> Option<PathBuf> {
        match self {
            Agent::Antigravity => ralphy_proc_util::antigravity::locate_agy(),
            Agent::Cursor => ralphy_proc_util::cursor::locate_cursor(),
            Agent::OpenCode => ralphy_proc_util::opencode::locate_opencode(),
            Agent::Claude | Agent::Codex | Agent::Copilot | Agent::Kimi => {
                ralphy_proc_util::locate_program(self.program_name())
            }
        }
    }

    fn resolve_program(self) -> OsString {
        self.locate_program()
            .map_or_else(|| self.program_name().into(), PathBuf::into_os_string)
    }
}

/// Where the id goes in a launch that resumes a conversation.
#[derive(Debug, Clone, Copy)]
enum Resume {
    /// A flag and the id, after the other arguments.
    Flag(&'static str),
    /// A subcommand and the id, before the other arguments.
    Subcommand(&'static str),
}

/// Environment override pointing the launcher at a stand-in program (the test
/// helper bin). A test-only seam — inert in production — because an integration
/// test's binary is not reachable from a `#[cfg(test)]` path in the compiled lib.
const AGENT_OVERRIDE_ENV: &str = "RALPHY_DAEMON_AGENT_OVERRIDE";

/// The program a console of `agent` starts.
pub(crate) fn launch_program(agent: Agent) -> OsString {
    std::env::var_os(AGENT_OVERRIDE_ENV).unwrap_or_else(|| agent.resolve_program())
}

/// Build the launch spec for `agent` at the given terminal size. The program
/// is resolved through `ralphy_proc_util::resolve_program` (Windows
/// `.cmd`/`.exe` shims included), unless `RALPHY_DAEMON_AGENT_OVERRIDE` names a
/// program to run instead.
///
/// `root` is the primary tree — every `.ralphy/`-backed read (Claude's name
/// opt-in, Cursor's indexing opt-in) resolves
/// there, because a checkout has no `.ralphy/`; `cwd` is where the child runs:
/// `root` itself, or a checkout's directory (ADR-0063 §3). No vendor is ever
/// handed a worktree flag: the worktree is Ralphy's and arrives as `cwd`.
///
/// Claude alone can carry a name. Its sessions address each other by display
/// name, and the name it picks for itself is `<folder>-<2 hex>`, which cannot
/// be told from the other consoles open on the same repo. The workbench
/// replaces it with `wb-` + the folded console name (`fincal #1` →
/// `wb-fincal-1`, ADR-0066 §6), or with [`console_name`] when the launch
/// carries no console name.
///
/// The name is OPT-IN and off by default ([`claude_console_named`]): renaming
/// a session changes the address every other session knows it by. Off, no
/// `--name` is passed and `spec.name` stays `None`.
pub fn spec_for(
    agent: Agent,
    root: &Path,
    cwd: PathBuf,
    repo_slug: &str,
    (rows, cols): (u16, u16),
) -> SessionSpec {
    spec_with_status(agent, root, cwd, repo_slug, None, rows, cols, None)
}

/// [`spec_for`] with the agent-state slot (ADR-0059 §5): for a vendor with
/// hooks — Claude, today — the daemon writes `<store>/sessions/<id>.settings.json`
/// registering the status hook set and passes it as `--settings`, and the
/// PTY environment gets `RALPHY_STATUS_FILE=<store>/sessions/<id>.agent-status.jsonl`.
/// The operator's own `~/.claude/settings.json` keeps its say: the vendor
/// merges `--settings` over it and hook entries are additive. A failed write
/// launches the console WITHOUT the hooks (warned, never refused): a dot is
/// not worth a console.
///
/// `console` is the console name the shell sent with a new launch; with
/// Claude's name opt-in on, its folded form is the `--name`.
#[expect(
    clippy::too_many_arguments,
    reason = "the agent, its paths and names, the size and the status files; a public function"
)]
pub fn spec_with_status(
    agent: Agent,
    root: &Path,
    cwd: PathBuf,
    repo_slug: &str,
    console: Option<&str>,
    rows: u16,
    cols: u16,
    status: Option<crate::agent_state::StatusFiles>,
) -> SessionSpec {
    let program = launch_program(agent);
    let mut spec = SessionSpec {
        program,
        args: Vec::new(),
        cwd,
        rows,
        cols,
        env: Vec::new(),
        name: None,
        status: None,
        unreported_reason: None,
        start_notice: None,
        conversation: None,
    };
    match agent {
        Agent::Claude => add_claude_launch(&mut spec, root, repo_slug, console, status),
        Agent::Codex => add_codex_launch(&mut spec, status),
        Agent::OpenCode => add_opencode_launch(&mut spec, status),
        Agent::Antigravity => antigravity::add_antigravity_launch(&mut spec, root, status),
        Agent::Copilot => add_copilot_launch(&mut spec, status),
        Agent::Kimi => kimi::add_kimi_launch(&mut spec, status),
        Agent::Cursor => {}
    }
    spec
}

/// Make the launch `spec` of `agent` continue the conversation `id` in place of
/// a new one (ADR-0083 D1). The spec of an agent that cannot resume stays as
/// it is.
pub fn continue_agent_conversation(agent: Agent, spec: &mut SessionSpec, id: String) {
    if agent == Agent::Claude {
        return continue_conversation(spec, id);
    }
    match agent.resume_form() {
        Some(Resume::Flag(flag)) => spec.args.extend([flag.into(), OsString::from(&id)]),
        Some(Resume::Subcommand(name)) => {
            spec.args.splice(0..0, [name.into(), OsString::from(&id)]);
        }
        None => return,
    }
    spec.conversation = Some(LaunchConversation {
        id,
        continued: true,
    });
}

/// Name the console's status file in `RALPHY_STATUS_FILE`, and tail it.
fn tail_status_file(spec: &mut SessionSpec, files: crate::agent_state::StatusFiles) {
    spec.env.push((
        OsString::from(crate::agent_state::STATUS_ENV),
        files.status.clone().into_os_string(),
    ));
    spec.status = Some(files);
}

/// The Codex part of [`spec_with_status`]: the status hooks as `-c`
/// arguments, and `RALPHY_STATUS_FILE`. Codex takes the hooks inline, so no
/// settings file is written (ADR-0085 D3). The TUI has no subcommand, so the
/// `-c` arguments are all on one side of it. A failed write launches the
/// console without the hooks, as for Claude.
fn add_codex_launch(spec: &mut SessionSpec, status: Option<crate::agent_state::StatusFiles>) {
    let Some(files) = status else {
        return;
    };
    // The trust flag would also run the project's own hooks with no trust
    // prompt (ADR-0085 amendment of 2026-10-29).
    if ralphy_proc_util::hook_form::codex_project_has_hooks(&spec.cwd) {
        spec.unreported_reason = Some(crate::agent_state::CODEX_OWN_HOOKS_REASON.to_owned());
        return;
    }
    if let Err(e) = files.create_status() {
        tracing::warn!(
            error = %e,
            "could not write the console's agent-state file; launching without the hooks"
        );
        return;
    }
    spec.args.extend(
        crate::agent_state::codex_console_hook_args()
            .into_iter()
            .map(OsString::from),
    );
    tail_status_file(spec, files);
}

/// The Copilot part of [`spec_with_status`]: the plugin folder with the status
/// hooks as `--plugin-dir`, and `RALPHY_STATUS_FILE`. The operator's own
/// plugins and hooks still load. A failed write launches the console without
/// the hooks, as for Claude.
fn add_copilot_launch(spec: &mut SessionSpec, status: Option<crate::agent_state::StatusFiles>) {
    let Some(files) = status else {
        return;
    };
    let exe = PathBuf::from(crate::dispatch::ralphy_exe());
    match files.create_copilot(&exe) {
        Ok(Some(folder)) => {
            spec.args.push(OsString::from("--plugin-dir"));
            spec.args.push(folder.into_os_string());
            tail_status_file(spec, files);
        }
        Ok(None) => {}
        Err(e) => tracing::warn!(
            error = %e,
            "could not write the console's Copilot plugin; launching without the hooks"
        ),
    }
}

/// The `OpenCode` part of [`spec_with_status`]: the state plugin, named
/// in `OPENCODE_CONFIG_CONTENT`, and `RALPHY_STATUS_FILE` (ADR-0085 D2). The
/// config holds the plugin only: `OpenCode` merges it with the operator's own
/// config, so their settings and plugins still load. A failed write launches
/// the console without the plugin, as for Claude. `PWD` is the folder of the
/// console, set before every early return: 2.x reads it as the project folder.
/// A 2.x console runs `--standalone` (ADR-0076 D5): the operator's shared
/// `opencode serve --service` ignores the console's env, so the plugin would not load.
fn add_opencode_launch(spec: &mut SessionSpec, status: Option<crate::agent_state::StatusFiles>) {
    add_opencode_launch_with(
        spec,
        status,
        ralphy_proc_util::opencode::read_opencode_version,
    );
}

/// [`add_opencode_launch`] with the version read as a parameter. The plugin
/// is the one of the version of the program the console launches: a file on
/// 1.x, a folder on 2.x. A version that is unreadable or unsupported launches
/// the console with no plugin, never refused (ADR-0094 D1c).
fn add_opencode_launch_with(
    spec: &mut SessionSpec,
    status: Option<crate::agent_state::StatusFiles>,
    read_version: impl Fn(&Path) -> Result<OpenCodeVersion, OpenCodeVersionError>,
) {
    let folder = spec.cwd.clone().into_os_string();
    spec.env.push((OsString::from("PWD"), folder));
    let major = match read_version(Path::new(&spec.program)) {
        Ok(version) => version.major,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "could not read the OpenCode version; launching without the agent-state plugin"
            );
            return;
        }
    };
    if major == OpenCodeMajor::V2 {
        spec.args.insert(0, OsString::from(OPENCODE_STANDALONE));
    }
    let Some(files) = status else {
        return;
    };
    let plugin = match files.create_opencode(major) {
        Ok(Some(plugin)) => plugin,
        Ok(None) => return,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "could not write the console's agent-state plugin; launching without it"
            );
            return;
        }
    };
    spec.env.push((
        OsString::from("OPENCODE_CONFIG_CONTENT"),
        OsString::from(crate::agent_state::opencode::console_config(&plugin)),
    ));
    tail_status_file(spec, files);
}

/// Whether the operator opted in to Cursor's codebase upload for `repo_root`,
/// read from `<repo_root>/.ralphy/settings.json`'s
/// `["cursor"]["allow_codebase_indexing_i_understand_the_risk"]`.
///
/// The schema is `ralphy-agent-cursor`'s `CursorSettings`, but the daemon may not
/// import the core (ADR-0032 §10), so it reparses the file — the same precedent
/// `registry.rs` sets for `repos.toml`. `the_optin_key_matches_the_adapters_own_schema`
/// reds if the adapter renames either key.
///
/// INVARIANT: every failure path — no file, unreadable, malformed JSON, wrong
/// type — yields `false`. Refusal is the safe default: an unreadable settings
/// file must never be what opens the upload.
pub fn cursor_indexing_allowed(repo_root: &Path) -> bool {
    let path = repo_root.join(".ralphy").join("settings.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("cursor")?
                .get("allow_codebase_indexing_i_understand_the_risk")?
                .as_bool()
        })
        .unwrap_or(false)
}

/// A `bool` opt-in of `section` in `<repo_root>/.ralphy/settings.json`.
/// Every failure path yields `false`.
fn section_opt_in(repo_root: &Path, section: &str, key: &str) -> bool {
    settings_section(repo_root, section)
        .and_then(|section| section.get(key)?.as_bool())
        .unwrap_or(false)
}

/// One agent's section of `<repo_root>/.ralphy/settings.json`, or `None` when
/// the file or the section cannot be read.
fn settings_section(repo_root: &Path, section: &str) -> Option<serde_json::Value> {
    let path = repo_root.join(".ralphy").join("settings.json");
    let text = std::fs::read_to_string(path).ok()?;
    let mut settings = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    settings.get_mut(section).map(serde_json::Value::take)
}

#[cfg(test)]
mod tests;
