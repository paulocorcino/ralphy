//! The Claude part of a console launch: its conversation id, the opt-in name,
//! the opt-in classic screen and the agent-state hooks.

use std::ffi::OsString;
use std::path::Path;

use super::claude_limits::claude_console_limits;
use super::naming::claude_session_name;
use super::{section_opt_in, tail_status_file, LaunchConversation, SessionSpec};

/// Claude Code's switch to its classic renderer. Its docs
/// (code.claude.com/docs/en/env-vars.md, read 2026-10-24) say it takes
/// precedence over `CLAUDE_CODE_NO_FLICKER` and the `tui` setting, so the
/// opt-in holds whatever the operator's own Claude settings say.
const CLAUDE_CLASSIC_SCREEN_ENV: &str = "CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN";

/// The flag that gives a new conversation its id.
const NEW_CONVERSATION: &str = "--session-id";

/// Make the Claude launch `spec` continue the conversation `id` in place of
/// the new one it opens (ADR-0083 D1). A spec with no conversation stays as
/// it is.
pub fn continue_conversation(spec: &mut SessionSpec, id: String) {
    let mut args = spec
        .args
        .iter_mut()
        .skip_while(|a| a.as_os_str() != NEW_CONVERSATION);
    let (Some(flag), Some(value)) = (args.next(), args.next()) else {
        return;
    };
    *flag = OsString::from("--resume");
    *value = OsString::from(&id);
    spec.conversation = Some(LaunchConversation {
        id,
        continued: true,
    });
}

/// The Claude part of [`spec_with_status`](super::spec_with_status): a new
/// conversation id, the opt-in name, the opt-in classic screen, the
/// agent-state hooks and the limits of the repo.
pub(super) fn add_claude_launch(
    spec: &mut SessionSpec,
    root: &Path,
    repo_slug: &str,
    console: Option<&str>,
    status: Option<crate::agent_state::StatusFiles>,
) {
    let id = uuid::Uuid::new_v4().to_string();
    spec.args.push(OsString::from(NEW_CONVERSATION));
    spec.args.push(OsString::from(&id));
    spec.conversation = Some(LaunchConversation {
        id,
        continued: false,
    });
    if claude_console_named(root) {
        let chosen = claude_session_name(repo_slug, console);
        spec.args.push(OsString::from("--name"));
        spec.args.push(OsString::from(&chosen));
        spec.name = Some(chosen);
    }
    if claude_console_classic_screen(root) {
        spec.env.push((
            OsString::from(CLAUDE_CLASSIC_SCREEN_ENV),
            OsString::from("1"),
        ));
    }
    if let Some(files) = status {
        // The version read names the program the console runs, so the entry
        // has the form that Claude Code version runs.
        let hook = crate::agent_state::console_hook(Path::new(&spec.program));
        let guard = crate::agent_state::console_guard_hook(Path::new(&spec.program));
        match files.write_with_env(&hook, &guard, &claude_console_limits(root)) {
            Ok(()) => {
                if let Some(settings) = &files.settings {
                    spec.args.push(OsString::from("--settings"));
                    spec.args.push(settings.clone().into_os_string());
                }
                tail_status_file(spec, files);
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "could not write the console's settings file; launching without the \
                     agent-state hooks and the limits of this repo"
                );
            }
        }
    }
}

/// Whether the operator opted in to Ralphy naming this repo's Claude consoles,
/// read from `<repo_root>/.ralphy/settings.json`'s `["claude"]["console_name"]`.
///
/// The schema is `ralphy-agent-claude`'s `ClaudeSettings`, but the daemon may not
/// import the core (ADR-0032 §10), so it reparses the file — the same precedent
/// `cursor_indexing_allowed` sets, and `registry.rs` sets for `repos.toml`.
/// `the_console_name_key_matches_the_adapters_own_schema` reds if the adapter
/// renames either the section or the key.
///
/// INVARIANT: every failure path — no file, unreadable, malformed JSON, wrong
/// type — yields `false`. Absent is off: a name is what the operator asks for,
/// and a settings file that cannot be read is not an answer.
pub fn claude_console_named(repo_root: &Path) -> bool {
    claude_opt_in(repo_root, "console_name")
}

/// Whether the operator opted in to starting this repo's Claude consoles in
/// Claude Code's classic renderer, read from `["claude"]["console_classic_screen"]`
/// with the same reparse and the same invariant as [`claude_console_named`].
/// `the_classic_screen_key_matches_the_adapters_own_schema` reds if the
/// adapter renames the key.
pub(super) fn claude_console_classic_screen(repo_root: &Path) -> bool {
    claude_opt_in(repo_root, "console_classic_screen")
}

/// A `bool` opt-in of the `claude` section of `<repo_root>/.ralphy/settings.json`.
/// Every failure path yields `false`.
fn claude_opt_in(repo_root: &Path, key: &str) -> bool {
    section_opt_in(repo_root, "claude", key)
}
