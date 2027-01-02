//! Ralphy's command-line entry point and composition root: parse flags, resolve
//! the repo, build the queue, build the Claude adapter, and hand off to the core
//! queue lifecycle.
#![cfg_attr(
    test,
    expect(
        clippy::disallowed_methods,
        reason = "nextest runs each test in its own process, so a test may change its environment"
    )
)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use clap::FromArgMatches;
use ralphy_core::{git, Usage, Workspace};
use tracing::warn;

#[macro_use]
mod output;

mod agent_push;
mod antigravity;
mod blob;
mod changes;
mod cli;
mod config;
mod console;
mod console_launcher;
mod daemon;
mod delivery;
mod doctor;
mod events;
mod failure_exit;
mod guard;
mod guide;
mod hook;
mod host;
mod init;
mod install;
mod issues;
mod models;
mod mutate;
mod open;
mod plan_progress;
mod pricing;
mod quota;
mod run;
mod runlock;
mod runstate;
mod schedule;
mod split_agent;
mod stop;
mod sync;
mod telegram;
mod tray;
mod triage;
mod ui;
mod uninstall;
mod update;
mod usage;
mod vault;
mod wording;

#[cfg(test)]
#[path = "../../ralphy-daemon/tests/support/golden.rs"]
mod golden;

use cli::{Cli, Command, ConsolidateArgs, HookCommand};
// Re-exported at the crate root so `crate::CliAgent` stays a stable path for the
// sibling modules that select on it (e.g. `models`) after the CLI defs moved to
// `cli.rs`.
pub(crate) use cli::CliAgent;

/// The `expect` message of a `write!` to a `String`.
pub(crate) const WRITE_TO_STRING: &str = "a write to a String does not fail";

fn main() -> ExitCode {
    if let Some(code) = seal_bytes_exit_code().or_else(askpass_exit_code) {
        return code;
    }
    let cli = Cli::from_arg_matches(&cli::command().get_matches()).unwrap_or_else(|e| e.exit());
    install_tls_provider();
    run_command(cli.command).unwrap_or_else(|e| failure_exit::failure_exit(&e, cli.failure_format))
}

/// `ureq` is built without a TLS provider, and panics on the first HTTPS call when the
/// process has none.
#[expect(
    deprecated,
    reason = "rustls marks ring so because it has no post-quantum key exchange; aws-lc-rs has \
              one, and adds a large C library to every binary"
)]
fn install_tls_provider() {
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("main installs the only TLS provider, once");
}

fn run_command(command: Command) -> Result<ExitCode> {
    if !reads_the_console_mark(&command) {
        agent_push::remove_before_threads(ralphy_proc_util::GUARD_CONSOLE_ENV);
        agent_push::remove_before_threads(ralphy_proc_util::RUN_PUSH_ENV);
    }
    if matches!(command, Command::Daemon(_)) {
        agent_push::lift();
    }
    if let Some(repo) = agent_repo_outside_run(&command) {
        run::strip_secret_tokens_from_env();
        agent_push::settle(repo, false)?;
    }
    let outcome = match command {
        Command::Run(args) => run::run_cmd(&args),
        Command::Consolidate(args) => consolidate_cmd(args),
        Command::Models(args) => models::run(&args),
        Command::Config(args) => config::run(args),
        Command::Usage(args) => usage::usage_cmd(&args),
        Command::Hook(HookCommand::Stop) => {
            hook::run_stop_hook();
            Ok(())
        }
        Command::Hook(HookCommand::Guard {
            cost_gate,
            vendor,
            scope,
        }) => return Ok(guard::run_guard_hook(vendor, scope, cost_gate)),
        Command::Hook(HookCommand::Proof) => return Ok(hook::proof::run()),
        Command::Hook(HookCommand::Post) => {
            hook::run_post_hook();
            Ok(())
        }
        Command::Hook(HookCommand::Status { vendor, event }) => {
            hook::run_status_hook(vendor, event.as_deref());
            Ok(())
        }
        Command::Telegram(cmd) => telegram::run(cmd),
        Command::Install(args) => install::run(&args),
        Command::Doctor(args) => return doctor::run(&args),
        Command::Console(cmd) => return console::run(&cmd),
        Command::Uninstall(args) => uninstall::run(&args),
        Command::Init(args) => init::run(&args),
        Command::Triage(args) => triage::run(&args),
        Command::Issues(args) => issues::issues_cmd(&args),
        Command::Schedule(cmd) => schedule::run(cmd),
        Command::Daemon(args) => daemon::run(&args),
        Command::Tray(args) => return tray::run(&args),
        Command::Open => open::run(),
        Command::Guide => {
            guide::run();
            Ok(())
        }
        Command::Host(cmd) => host::run(&cmd),
        Command::Branch(cmd) => mutate::branch(cmd),
        Command::Worktree(cmd) => mutate::worktree(cmd),
        Command::Label(cmd) => mutate::label(cmd),
        Command::Changes(cmd) => changes::changes(cmd),
        Command::Blob(cmd) => blob::blob(cmd),
        Command::Sync(cmd) => sync::sync(cmd),
        Command::Antigravity(cmd) => antigravity::antigravity(&cmd),
        Command::Quota(cmd) => quota::quota(&cmd),
        Command::Stop(args) => stop::stop(&args),
        Command::Update(args) => return update::run(&args),
        Command::Vault(cmd) => return vault::run(cmd),
        Command::ConsoleLauncher(args) => return Ok(console_launcher::run(&args)),
    };
    outcome.map(|()| ExitCode::SUCCESS)
}

/// A Ralphy in WSL starts this binary on Windows to protect or open the bytes of its store key.
/// It answers before anything else runs, and writes no log. `None` when this process is not
/// asked that.
// ADR-0109 D4 item 3.
fn seal_bytes_exit_code() -> Option<ExitCode> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args != [ralphy_daemon::sealed::SEAL_BYTES] {
        return None;
    }
    let (stdin, stdout) = (std::io::stdin().lock(), std::io::stdout().lock());
    match ralphy_daemon::sealed::seal_bytes(stdin, stdout) {
        Ok(true) => Some(ExitCode::SUCCESS),
        Ok(false) => Some(ExitCode::FAILURE),
        Err(e) => {
            eoutln!("{e}");
            Some(ExitCode::FAILURE)
        }
    }
}

/// `ssh` starts this binary as its askpass program, with the prompt as the
/// only argument, for a password or the passphrase of the peer key. `None` when
/// this process is not that program.
fn askpass_exit_code() -> Option<ExitCode> {
    let env = std::env::var_os(ralphy_daemon::peer::askpass::ASKPASS_ENV)?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [prompt] = args.as_slice() else {
        return None;
    };
    let stdout = std::io::stdout().lock();
    match ralphy_daemon::peer::askpass::run_child(
        &env.to_string_lossy(),
        &prompt.to_string_lossy(),
        stdout,
    ) {
        Ok(()) => Some(ExitCode::SUCCESS),
        Err(e) => {
            eoutln!("{e:#}");
            Some(ExitCode::FAILURE)
        }
    }
}

/// Only the guard hook reads the daemon's console mark, and the console
/// launcher passes it on to the agent. Every other command drops it, so a run
/// started from a console never inherits it.
// ADR-0093 D4.
fn reads_the_console_mark(command: &Command) -> bool {
    matches!(
        command,
        Command::Hook(HookCommand::Guard { .. }) | Command::ConsoleLauncher(_)
    )
}

/// The repo of a command other than `run` that starts an agent session: that
/// agent never pushes (ADR-0093 D7). No such command
/// reads the event sink or Telegram token, so both leave the environment
/// before the agent can inherit them. `run` strips them itself, after it has
/// captured them.
// ADR-0072 D7.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "a new command starts no agent until it is named here"
)]
fn agent_repo_outside_run(command: &Command) -> Option<&Path> {
    match command {
        Command::Triage(args) => Some(&args.repo),
        Command::Init(args) => Some(&args.repo),
        Command::Consolidate(args) => Some(&args.repo),
        _ => None,
    }
}

/// The default consolidation model/effort per vendor when the operator names none.
/// Claude keeps the deliberate opus/medium pairing (curation is judgment-heavy);
/// every other adapter passes `None`, letting it resolve its own default model and
/// (for Kimi/OpenCode, which have no reasoning-effort knob) ignore `effort`.
pub(crate) fn consolidate_defaults(
    agent: CliAgent,
) -> (Option<&'static str>, Option<&'static str>) {
    match agent {
        CliAgent::Claude => (Some("opus"), Some("medium")),
        CliAgent::Antigravity
        | CliAgent::Codex
        | CliAgent::Copilot
        | CliAgent::Grok
        | CliAgent::Kimi
        | CliAgent::OpenCode => (None, None),
    }
}

/// The agent that runs a consolidation session, and its model and effort
/// (`None` = the adapter's default).
#[derive(Clone, Copy)]
pub(crate) struct Consolidator<'a> {
    pub agent: CliAgent,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
}

/// Dispatch the one-shot knowledge-consolidation session to the selected agent's
/// adapter (docs/adr/0031). Each adapter drives the SAME vendor-neutral charter
/// (`ralphy_core::PROMPT_CONSOLIDATE`); only the CLI invocation differs. Mirrors
/// the `diagnose_with_agent`/triage dispatch so `--agent` selects the vendor here
/// exactly as it does for the plan/execute loop and the other one-shots.
///
/// Returns the invocation's [`Usage`] (issue #269): the consolidation pass is a
/// real vendor call, so its tokens are folded into the run total and the ledger
/// rather than dropped. Only Grok Build parses a live token count today; the other
/// adapters report `Usage::default()` until their own parser is wired.
fn consolidate_with_agent(
    consolidator: Consolidator<'_>,
    ws: &Workspace,
    run_dir: &Path,
    timeout: std::time::Duration,
) -> Result<Usage> {
    let Consolidator {
        agent,
        model,
        effort,
    } = consolidator;
    match agent {
        CliAgent::Claude => ralphy_agent_claude::consolidate_knowledge(
            ws,
            run_dir,
            model,
            effort,
            timeout,
            config::claude_guard_proof_waiver(ws.repo_root()),
        ),
        CliAgent::Codex => {
            ralphy_agent_codex::consolidate_knowledge(ws, run_dir, model, effort, timeout)
        }
        CliAgent::Copilot => {
            ralphy_agent_copilot::consolidate_knowledge(ws, run_dir, model, effort, timeout)
        }
        CliAgent::Grok => {
            ralphy_agent_grok::consolidate_knowledge(ws, run_dir, model, effort, timeout)
        }
        CliAgent::Kimi => {
            ralphy_agent_kimi::consolidate_knowledge(ws, run_dir, model, effort, timeout)
        }
        CliAgent::OpenCode => {
            ralphy_agent_opencode::consolidate_knowledge(ws, run_dir, model, effort, timeout)
        }
        CliAgent::Antigravity => ralphy_agent_antigravity::consolidate_knowledge(
            ws,
            run_dir,
            antigravity::one_shot_options(ws.repo_root(), model, effort, timeout),
        ),
    }
}

/// The shared consolidation step behind both `ralphy consolidate` and the
/// automatic end-of-run trigger: run the curation session, verify it actually
/// rewrote `KNOWLEDGE.md` AND that the result passes the structural gate
/// (`knowledge::validate_knowledge`), then archive ONLY the notes the session
/// declared folded (its `<!-- folded: ... -->` marker) into `knowledge/raw/` —
/// unfolded notes stay loose, named in a warning, for the next pass. Returns
/// how many notes were archived, paired with the consolidation invocation's
/// [`Usage`] (issue #269) so the caller can fold it into the run total and the
/// ledger. Errors — leaving every note loose for a retry and restoring the
/// pre-session `KNOWLEDGE.md` — when the session left the file missing, unchanged,
/// or structurally malformed (the rejected output is kept as `KNOWLEDGE.rejected.md`
/// in the run dir for inspection). `notes` must be non-empty; callers gate on
/// `loose_notes` first.
///
/// Callers are responsible for clearing `ANTHROPIC_API_KEY` (the subscription-quota
/// sentinel) before this runs — `run` and `consolidate` both do so as their first
/// statement.
fn run_consolidation(
    consolidator: Consolidator<'_>,
    ws: &Workspace,
    run_dir: &Path,
    max_minutes: u64,
    notes: &[PathBuf],
) -> Result<(usize, Usage)> {
    use anyhow::{bail, Context};
    use ralphy_core::knowledge;

    std::fs::create_dir_all(run_dir)
        .with_context(|| format!("creating the run folder {}", run_dir.display()))?;

    // The curated file before the session, to verify the session produced one.
    let before = std::fs::read_to_string(ws.knowledge_file()).ok();

    let usage = consolidate_with_agent(
        consolidator,
        ws,
        run_dir,
        std::time::Duration::from_secs(max_minutes * 60),
    )?;

    let after = std::fs::read_to_string(ws.knowledge_file()).ok();
    let after = match after {
        Some(a) if before.as_deref() != Some(a.as_str()) => a,
        _ => bail!(
            "the session left KNOWLEDGE.md missing or unchanged — notes kept loose (see {})",
            run_dir.join("consolidate.log").display()
        ),
    };

    // Structural gate: a truncated/mangled file must not count as success. On
    // rejection restore the pre-session curated file (a mangled one would
    // poison every reader until the next consolidation) and keep the rejected
    // output beside the log for inspection.
    let folded = match knowledge::validate_knowledge(&after) {
        Ok(folded) => folded,
        Err(e) => {
            keep_rejected_knowledge(run_dir, &after);
            let restore = match &before {
                Some(b) => std::fs::write(ws.knowledge_file(), b),
                None => std::fs::remove_file(ws.knowledge_file()),
            };
            restore.context("restoring the pre-session KNOWLEDGE.md")?;
            bail!(
                "the session produced a malformed KNOWLEDGE.md ({e:#}) — change rejected, \
                 notes kept loose (rejected file kept at {})",
                run_dir.join("KNOWLEDGE.rejected.md").display()
            );
        }
    };

    let (to_archive, leftover) = knowledge::partition_folded(notes, &folded);
    if !leftover.is_empty() {
        let names: Vec<String> = leftover
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        warn!(
            notes = %names.join(", "),
            "notes not folded by the session — kept loose for the next pass"
        );
    }
    let archived = knowledge::archive_notes(ws, &to_archive)?;
    Ok((archived, usage))
}

/// Keep the output the structural gate rejected beside the log, for inspection.
/// The caller reports the rejection itself, so a failed copy is only logged.
fn keep_rejected_knowledge(run_dir: &Path, rejected: &str) {
    let path = run_dir.join("KNOWLEDGE.rejected.md");
    if let Err(e) = std::fs::write(&path, rejected) {
        warn!(path = %path.display(), error = %e, "could not keep the rejected KNOWLEDGE.md");
    }
}

/// `ralphy consolidate`: run a one-shot agent session that curates the loose
/// knowledge notes into `KNOWLEDGE.md`, then archive the consumed notes under
/// `knowledge/raw/`. The session's only deliverable is the curated file — the
/// command verifies it actually changed before archiving anything, so a failed
/// or no-op session leaves the notes loose for a retry.
fn consolidate_cmd(args: ConsolidateArgs) -> Result<()> {
    use ralphy_core::knowledge;

    // Same subscription-quota sentinel as `run` (see the comment there).
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the first statement of the command on the main thread, so no \
                  other thread exists to read the environment while it changes"
    )]
    std::env::set_var("ANTHROPIC_API_KEY", "");

    let repo_root = git::resolve_toplevel(&args.repo)?;
    let ws = Workspace::new(&repo_root);

    let notes = knowledge::loose_notes(&ws);
    if notes.is_empty() {
        outln!("No loose knowledge notes under .ralphy/knowledge/ — nothing to consolidate.");
        return Ok(());
    }
    let names: Vec<String> = notes
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    outln!(
        "Consolidating {} note(s) into KNOWLEDGE.md: {}",
        notes.len(),
        names.join(", ")
    );

    let stamp = run::run_stamp();
    let run_dir = ws.run_dir(&stamp);

    // An explicit `--model`/`--effort` wins; otherwise fall back to the vendor's
    // default pairing (opus/medium for Claude, the adapter's own for the rest).
    let (def_model, def_effort) = consolidate_defaults(args.agent);
    let model = args.model.and_then(non_empty);
    let effort = args.effort.and_then(non_empty);

    let consolidator = Consolidator {
        agent: args.agent,
        model: model.as_deref().or(def_model),
        effort: effort.as_deref().or(def_effort),
    };
    let (archived, _usage) =
        run_consolidation(consolidator, &ws, &run_dir, args.max_minutes, &notes)?;
    outln!("Done: KNOWLEDGE.md updated, {archived} note(s) archived into .ralphy/knowledge/raw/.");
    Ok(())
}

/// Collapse an empty string to `None`, leaving a non-empty one as `Some`. The
/// shared helper the run orchestrator's adapter builders lean on so an empty
/// override never reaches an adapter as a real value.
pub(crate) fn non_empty(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(test)]
mod tests;
