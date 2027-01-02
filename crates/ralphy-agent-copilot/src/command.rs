//! Building the headless `copilot` invocation. A single point that fixes the
//! argv, mints the session id, and shrinks the blast radius Copilot ships with
//! on by default (ADR-0041 D7/D8).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ralphy_adapter_support::{denied_forge_writes, resolve_program};

/// Mint the session id Ralphy hands the CLI with `--session-id`. A v4 UUID: the
/// vendor's `sessions.id` primary key is a UUID, so the later usage slice (D10)
/// can read the row back by key instead of diffing a session store. Not a ULID —
/// 48 of a ULID's 128 bits are a timestamp, which would misrepresent the shape.
pub(crate) fn mint_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Build the headless `copilot` command both `plan` and `execute` go through.
///
/// The prompt is NEVER passed on argv and there is **no `-p`**: `prompt.execute.md`
/// is 23 884 bytes before the issue body is appended, against a Windows argv
/// ceiling of ~32 KB, so stdin is the only safe channel (ADR-0041 D2; spike C1
/// probe P3 verified a 24 250-byte payload arriving intact with no `-p` at all).
///
/// `--allow-all-tools` is *required* for non-interactive mode.
/// `--output-format json` selects the JSONL stream the parser reads (and avoids
/// the un-stress-tested `text` renderer under redirection).
/// `--session-id` is Ralphy's own minted id, so the session is addressable before
/// the child is even spawned.
///
/// Four flags shrink Copilot's default blast radius (D7), because each one is a
/// capability Ralphy's ethos forbids outright: `--no-remote-export` (no export of
/// the session to GitHub web/mobile), `--disable-builtin-mcps` (the bundled GitHub MCP server
/// holds the operator's token and can open PRs), `--no-auto-update` (a run must
/// not mutate its own toolchain mid-flight), `--no-ask-user` (disables the
/// `ask_user` tool outright — stronger than relying on the non-interactive mode
/// to auto-dismiss a prompt; no human is watching).
///
/// Remote control needs no flag: CLI 1.0.117 refuses `--no-remote`, and with CLI
/// 1.0.121 it is off unless `/remote on` is typed in an interactive session, which a
/// run never has (debug log: `Remote exporter setup: ... shouldStart=false`).
///
/// Three of the four are unconditional. `--disable-builtin-mcps` is the one the
/// operator can deliberately give back, via `allow_builtin_mcps` (persisted as
/// `copilot.allow_builtin_mcp_servers_i_understand_the_risk`) — the D7 escape
/// hatch, which also suppresses the receipt guard below.
///
/// `--model` is passed only when the operator supplied one: omission selects the
/// account's *current default*, which is the correct default rather than a
/// degraded fallback, and a hardcoded id hard-fails every run on a free plan
/// (ADR-0041 D4, spike §4a).
///
/// `--effort` follows the same omit-by-default rule (D5), and `effort` is already
/// CLAMPED when it arrives here: Copilot's effort vocabulary is per-model, so
/// `crate::effort` maps the operator's request onto the chosen model's published
/// support list before this function sees it (D5a). A `None` means the operator
/// asked for nothing, the model takes no effort argument, or no support list was
/// knowable — in every case the flag is omitted and the model's own default wins.
///
/// The repo root is set with `current_dir`, not `-C`: the CLI honours the spawned
/// process's cwd (spike C1).
///
/// The flags are no longer merely trusted: `crate::guards` now asserts BOTH in
/// band — the D7 receipt (`session.mcp_servers_loaded` must report every builtin
/// server off, and an absent receipt fails closed) and D11's `continueOnAutoMode`,
/// checked as a preflight before any child is spawned.
///
/// One `--deny-tool=shell(<command>:*)` per forge write Ralphy forbids
/// (`denied_forge_writes`, ADR-0072 D6, ADR-0041 D7 amendment): a deny rule wins
/// over `--allow-all-tools`, and the refused call reaches the model as a tool
/// error while the session goes on. Measured with CLI 1.0.90: the exact form
/// `shell(gh pr create)` does NOT match `gh pr create --help`, the `:*` form
/// does, also behind a pipe or `cd . ;`; `shell(git push:*)` also refuses
/// `git -C . push`; `gh pr view` and `git status` keep running. CLI 1.0.75
/// honours the `git push` rule and ignores every `gh pr` rule.
///
/// The model and effort a run asks for; `None` leaves the vendor's default.
#[derive(Clone, Copy)]
pub(crate) struct ModelChoice<'a> {
    pub(crate) model: Option<&'a str>,
    pub(crate) effort: Option<&'a str>,
}

/// `images` (D12): one `--attachment <path>` per entry, valid only in
/// non-interactive mode (which is Ralphy's mode); an empty slice emits nothing.
pub(crate) fn build_copilot_command(
    session_id: &str,
    choice: ModelChoice<'_>,
    work_dir: &Path,
    allow_builtin_mcps: bool,
    images: &[PathBuf],
) -> Command {
    let mut cmd = Command::new(resolve_program("copilot"));
    cmd.current_dir(work_dir)
        .arg("--allow-all-tools")
        .arg("--output-format")
        .arg("json")
        .arg("--session-id")
        .arg(session_id)
        .arg("--no-remote-export")
        .arg("--no-auto-update")
        .arg("--no-ask-user");
    if !allow_builtin_mcps {
        cmd.arg("--disable-builtin-mcps");
    }
    for words in denied_forge_writes() {
        cmd.arg(format!("--deny-tool=shell({}:*)", words.join(" ")));
    }
    if let Some(m) = choice.model {
        cmd.arg("--model").arg(m);
    }
    if let Some(e) = choice.effort {
        cmd.arg("--effort").arg(e);
    }
    for p in images {
        cmd.arg("--attachment").arg(p);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // D8: the three token variables are removed so an inherited operator
        // token can never authenticate the child. Copilot's own OAuth session
        // (`copilot login`) is the only credential Ralphy drives it with — an
        // ambient PAT would silently widen the run's GitHub reach.
        .env_remove("COPILOT_GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    cmd
}

/// `copilot skill list --json`, run in `repo`: Copilot's own skill discovery for
/// that directory, with no model call and no session (ADR-0041 D9 amendment of
/// 2026-10-01). Same D8 scrub as a session, so the listing sees what the session
/// would see.
pub(crate) fn build_copilot_skill_list_command(repo: &Path) -> Command {
    let mut cmd = Command::new(resolve_program("copilot"));
    cmd.current_dir(repo)
        .args(["skill", "list", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("COPILOT_GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    cmd
}

/// The one-shot sibling for `tasks.rs` (diagnose/draft/triage/consolidate) — same
/// argv, same D7 flags, same D8 env scrub, `effort` always `None` (D5), escape
/// hatch never on for a one-shot.
pub(crate) fn build_copilot_init_command(
    model: Option<&str>,
    cwd: &Path,
    images: &[PathBuf],
) -> Command {
    build_copilot_command(
        &mint_session_id(),
        ModelChoice {
            model,
            effort: None,
        },
        cwd,
        false,
        images,
    )
}

#[cfg(test)]
mod tests;
