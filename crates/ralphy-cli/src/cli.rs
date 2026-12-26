//! The clap CLI surface: the top-level `Cli`/`Command`, the `run`/`consolidate`
//! argument structs, and the CLI-only agent/branch-mode selector enums (the
//! internal `Hook` subcommands are in `cli/hook.rs`). Kept as a CLI concern separate from the
//! composition root (`main.rs`) and the run orchestrator (`run.rs`); the enums map
//! into the core's own types at the boundary (docs/adr/0004, docs/adr/0002).

use crate::WRITE_TO_STRING;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::builder::{EnumValueParser, PossibleValue, TypedValueParser};
use clap::error::{ErrorKind, Result as ClapResult};
use clap::{Args, Parser, Subcommand, ValueEnum};
use ralphy_core::BranchMode;
use std::ffi::OsStr;

use crate::{
    antigravity, blob, changes, config, console, console_launcher, daemon, doctor, host, init,
    install, issues, models, mutate, quota, schedule, stop, sync, telegram, tray, triage,
    uninstall, update, usage, vault,
};

mod agent;
mod examples;
mod hook;
mod run_args;

pub(crate) use agent::CliAgent;
pub(crate) use hook::{GuardScope, GuardVendor, HookCommand, HookVendor};
pub(crate) use run_args::RunArgs;

#[derive(Parser)]
#[command(
    name = "ralphy",
    about = "Work a repo's GitHub issue queue with an agent CLI.",
    // Reports the git-published version captured by build.rs (e.g. `v0.1.0-rc2`),
    // not the Cargo manifest version. We bind lowercase `-v` (clap's default short is
    // the uppercase `-V`); the run flags use long-only `--verbose`, leaving `-v` free
    // at the top level. `disable_version_flag` drops clap's auto-generated `--version`
    // so the custom arg below is the sole owner of the flag.
    version = env!("RALPHY_VERSION"),
    disable_version_flag = true,
)]
pub(crate) struct Cli {
    /// Print the version and exit.
    #[arg(short = 'v', long = "version", action = clap::ArgAction::Version)]
    version: (),

    /// How Ralphy reports an error: text for a person, or one JSON line on stderr.
    #[arg(long, global = true, value_enum, default_value_t)]
    pub(crate) failure_format: crate::failure_exit::FailureFormat,

    #[command(subcommand)]
    pub(crate) command: Command,
}

/// The top-level commands, in the order `--help` lists them.
#[derive(Subcommand)]
pub(crate) enum Command {
    // Getting started.
    /// Print the guide for an agent: safe commands, tasks with examples, and
    /// every command in one line.
    ///
    /// It prints the guide of this version, with no repo and no network.
    Guide,
    /// Make `ralphy` a command you can run from any folder.
    ///
    /// It links (or copies) this program into a folder on your PATH.
    Install(install::InstallArgs),
    /// Check this computer for the tools Ralphy runs.
    ///
    /// It checks git, a `gh` login, Python, the agent CLIs, and lingering on
    /// Linux, and prints the version it found. It also shows what the daemon
    /// of this computer found: the hooks of the agents, Telegram, the shell
    /// environment, the container of the consoles, how the daemon keeps its
    /// secrets, and each secret that does not open. It exits with an error
    /// when a required tool is missing.
    // ADR-0056 §12.
    Doctor(doctor::DoctorArgs),
    /// See the consoles of this computer's daemon and their processes.
    ///
    /// Each console runs its agent and everything the agent starts in one
    /// container. These commands read what is in each container from the
    /// running daemon.
    #[command(subcommand)]
    Console(console::ConsoleCommand),
    /// Remove Ralphy from this computer.
    ///
    /// It stops the daemon and removes its autostart, removes the installed
    /// `ralphy`, and takes it off your PATH. It keeps Ralphy's own folder
    /// unless you add `--purge`. Projects and GitHub labels are not changed.
    // ADR-0056 §12.
    Uninstall(uninstall::UninstallArgs),
    /// Set up a repo for Ralphy, one step at a time.
    ///
    /// It checks for Python, a `gh` login, a GitHub remote, and at least one
    /// agent CLI you are logged in to. Then it asks a few questions, writes the
    /// setup files on the branch `ralphy/init`, creates the GitHub labels, and
    /// lets an agent write the first issues, which you see before they are
    /// published. Run it again to continue where it stopped.
    // ADR-0012 stage 1.
    Init(init::InitArgs),
    /// Open Ralphy: its icon in the system tray, and the ADE in a window.
    ///
    /// It starts the daemon when it is not running, and gives the terminal
    /// back. It needs a desktop session; without one, run `ralphy daemon`.
    // ADR-0097 D19.
    Open,
    /// Start the daemon that serves the ADE to your browser.
    ///
    /// It runs in this terminal. Press Ctrl+C to stop it.
    // ADR-0032.
    Daemon(daemon::DaemonArgs),
    /// Show the tray icon that starts the daemon and opens the ADE.
    ///
    /// Its menu opens the ADE, starts the daemon, and quits. Quit also stops
    /// the daemon, and asks first while consoles are open. It runs on Windows,
    /// Linux and macOS, and it needs a desktop session; without one, run
    /// `ralphy daemon`.
    // ADR-0097 D1.
    Tray(tray::TrayArgs),
    /// Add, check, or remove another computer that the ADE reaches over
    /// SSH.
    #[command(subcommand)]
    Host(host::HostCommand),

    // Working the queue.
    /// Let an agent work through the repo's issue queue.
    ///
    /// An agent plans and then works each open issue with a queue label, such
    /// as `ready-for-agent`, one at a time. The commits go on a new run branch,
    /// unless you give `--branch-mode current`.
    Run(Box<RunArgs>),
    /// Ask the run in this repo to stop.
    ///
    /// The run reads the request and stops by itself; this command does not
    /// kill any process.
    // ADR-0054.
    Stop(stop::StopArgs),
    /// List the open issues, or show one issue in detail.
    ///
    /// The list shows what a run would do with each issue; `issues show <n>`
    /// shows one issue. Changes nothing. Use `--format json` or `--fields` for
    /// output that a script reads.
    ///
    /// An issue is `blocked` while a blocker is open. It is also `blocked`
    /// while a run closed a blocker on a branch that is not merged into the
    /// current branch: the list names that branch.
    // ADR-0020.
    Issues(issues::IssuesArgs),
    /// Let an agent sort the issues labeled `triage-agent`.
    ///
    /// Each one is promoted (made ready for an agent), consolidated (given one
    /// spec comment), or bounced (sent back to its author). You see a preview
    /// before anything changes; `--yes` skips it, for scheduled runs.
    // ADR-0017.
    Triage(triage::TriageArgs),
    /// Start `ralphy run` or `ralphy triage` on a timer.
    ///
    /// The operating system starts them (Windows Task Scheduler or cron). Add,
    /// show, or remove the timers.
    // ADR-0026.
    #[command(subcommand)]
    Schedule(schedule::ScheduleCommand),
    /// Merge the notes that runs leave into one `KNOWLEDGE.md`.
    ///
    /// The notes are in `.ralphy/knowledge/issue-<N>.md`. An agent merges them,
    /// removes repeated points, and checks them; the used notes move to
    /// `knowledge/raw/`.
    Consolidate(ConsolidateArgs),
    /// List, add, or remove worktrees (extra checkouts of the repo).
    ///
    /// The ADE keeps them under `.ralphy/worktrees/`.
    // ADR-0063.
    #[command(subcommand)]
    Worktree(mutate::WorktreeCommand),

    // Settings and reports.
    /// Change the Ralphy settings of this repo.
    ///
    /// For example `ralphy config set opencode.model <model>`.
    Config(config::ConfigArgs),
    /// Use the vault of this checkout: list, show, run a command with its secrets, set, add.
    #[command(subcommand)]
    Vault(vault::VaultCommand),
    /// Set up the optional Telegram messages about runs.
    #[command(subcommand)]
    Telegram(telegram::TelegramCommand),
    /// List the models an agent can use.
    ///
    /// Only `OpenCode`, the default, and Antigravity list them. Ralphy runs the
    /// agent's own command to list them.
    Models(models::ModelsArgs),
    /// Show the tokens the agents used in this project, and what they cost.
    ///
    /// Group the rows with `--by`, filter them with `--since`, or export them
    /// with `--format csv|json`. Costs use the prices of today; they are not
    /// saved.
    Usage(usage::UsageArgs),
    /// Update Ralphy to the newest release.
    ///
    /// It follows the `rc` or the `stable` channel. With `--check`, it only
    /// shows what is published.
    // ADR-0056.
    Update(update::UpdateArgs),

    // Run by the workbench and the agents; listed apart by `command()`.
    /// Hooks that the agent calls during a run.
    #[command(subcommand, hide = true)]
    Hook(HookCommand),
    /// List, create, or switch git branches.
    // ADR-0036 §6.
    #[command(subcommand, hide = true)]
    Branch(mutate::BranchCommand),
    /// Add or remove labels on an issue.
    // ADR-0036 §6.
    #[command(subcommand, hide = true)]
    Label(mutate::LabelCommand),
    /// List, stage, commit, or discard the changes in a repo.
    #[command(subcommand, hide = true)]
    Changes(changes::ChangesCommand),
    /// Print a file as it is in the last commit.
    #[command(subcommand, hide = true)]
    Blob(blob::BlobCommand),
    /// Compare the branch with its remote, fetch, pull, or push.
    // ADR-0036 §6.
    #[command(subcommand, hide = true)]
    Sync(sync::SyncCommand),
    /// Prepare the folder Ralphy owns for Antigravity.
    // ADR-0040 Amendment 3, ADR-0086 D8.
    #[command(subcommand, hide = true)]
    Antigravity(antigravity::AntigravityCommand),
    /// Read the plan quota of an agent.
    // ADR-0098 D2.
    #[command(subcommand, hide = true)]
    Quota(quota::QuotaCommand),
    // The first process of each console; only the daemon starts it, so it
    // has no summary and `--help` does not list it (ADR-0088 D3).
    #[command(hide = true)]
    ConsoleLauncher(console_launcher::ConsoleLauncherArgs),
}

/// The line of `ralphy --help` that sends an agent to the guide.
const AGENT_LINE: &str = "Agents: run `ralphy guide` for safe commands, tasks and examples.";

/// The CLI as `main` parses it. The hidden commands are the ones the ADE
/// and the agents run; `--help` lists them after the others, under their own
/// heading. The list is built from their own summaries, so it cannot drift.
pub(crate) fn command() -> clap::Command {
    use clap::CommandFactory;

    let cmd = Cli::command();
    let hidden: Vec<(String, String)> = cmd
        .get_subcommands()
        .filter(|sub| sub.is_hide_set())
        .filter_map(|sub| Some((sub.get_name().to_owned(), sub.get_about()?.to_string())))
        .collect();
    let width = hidden.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let header = cmd.get_styles().get_header();
    let mut text = format!(
        "{AGENT_LINE}\n\n{}Run for you by the ADE and the agents:{}\n",
        header.render(),
        header.render_reset()
    );
    for (name, about) in &hidden {
        writeln!(text, "  {name:width$}  {about}").expect(WRITE_TO_STRING);
    }
    examples::with_examples(cmd.after_help(text.trim_end().to_owned()))
}

#[derive(Args)]
pub(crate) struct ConsolidateArgs {
    /// Any folder inside the repo.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,

    /// The agent that merges the notes. The default is Claude. Every agent
    /// follows the same instructions.
    // ADR-0031.
    #[arg(long = "agent", value_parser = AgentParser::<CliAgent>::new(), default_value = "claude")]
    pub(crate) agent: CliAgent,

    /// The model that merges the notes. Default: the agent's own default (opus
    /// for Claude).
    #[arg(long)]
    pub(crate) model: Option<String>,

    /// Reasoning effort for the merge (Claude and Codex only). Default for
    /// Claude: `medium`.
    #[arg(long)]
    pub(crate) effort: Option<String>,

    /// Stop the agent after this many minutes.
    #[arg(long, default_value_t = 30)]
    pub(crate) max_minutes: u64,
}

/// The text of every agent argument given the removed `gemini` value.
// ADR-0086 D19: the daemon gives the same text, for one release.
const GEMINI_REMOVED: &str = "the Gemini CLI agent was removed: use --agent antigravity";

/// Clap's parser of an agent enum, except that `gemini` names its successor.
#[derive(Clone)]
pub(crate) struct AgentParser<E>(std::marker::PhantomData<E>);

impl<E> AgentParser<E> {
    pub(crate) fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<E: ValueEnum + Clone + Send + Sync + 'static> TypedValueParser for AgentParser<E> {
    type Value = E;

    fn parse_ref(
        &self,
        cmd: &clap::Command,
        arg: Option<&clap::Arg>,
        value: &OsStr,
    ) -> ClapResult<E> {
        if value == "gemini" {
            let message = format!("{GEMINI_REMOVED}\n");
            return Err(clap::Error::raw(ErrorKind::InvalidValue, message).with_cmd(cmd));
        }
        EnumValueParser::<E>::new().parse_ref(cmd, arg, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            E::value_variants().iter().filter_map(E::to_possible_value),
        ))
    }
}

/// The CLI's own branch-mode enum so `clap` stays a CLI concern; it converts into
/// the core's `BranchMode` (see docs/adr/0002).
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum CliBranchMode {
    New,
    Current,
}

impl From<CliBranchMode> for BranchMode {
    fn from(m: CliBranchMode) -> Self {
        match m {
            CliBranchMode::New => BranchMode::New,
            CliBranchMode::Current => BranchMode::Current,
        }
    }
}

#[cfg(test)]
mod tests;
