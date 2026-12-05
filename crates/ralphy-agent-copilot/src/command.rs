//! Building the headless `copilot` invocation. A single point that fixes the
//! argv, mints the session id, and shrinks the blast radius Copilot ships with
//! on by default (ADR-0041 D7/D8).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ralphy_adapter_support::{resolve_program, DENIED_FORGE_WRITES};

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
/// (`DENIED_FORGE_WRITES`, ADR-0072 D6, ADR-0041 D7 amendment): a deny rule wins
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
    for words in DENIED_FORGE_WRITES {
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
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn argv(cmd: &Command) -> Vec<String> {
        cmd.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn stem(cmd: &Command) -> String {
        PathBuf::from(cmd.get_program())
            .file_stem()
            .map_or_default(|s| s.to_string_lossy().into_owned())
    }

    /// The #229 baseline, pinned: with the escape hatch OFF nothing about the
    /// default argv changed when D7's hatch was introduced (#234).
    #[test]
    fn defaults_are_unchanged_from_229() {
        let id = mint_session_id();
        let cmd = build_copilot_command(
            &id,
            ModelChoice {
                model: None,
                effort: None,
            },
            Path::new("/repo"),
            false,
            &[],
        );
        assert_eq!(stem(&cmd), "copilot");

        let args = argv(&cmd);
        let pos = |flag: &str, val: &str| {
            let i = args.iter().position(|a| a == flag);
            assert!(i.is_some(), "missing {flag}: {args:?}");
            assert_eq!(args[i.unwrap() + 1], val, "value after {flag}: {args:?}");
        };
        assert!(
            args.contains(&"--allow-all-tools".to_owned()),
            "argv: {args:?}"
        );
        pos("--output-format", "json");
        pos("--session-id", &id);

        // D7: all four blast-radius flags, unconditionally.
        for flag in [
            "--no-remote-export",
            "--disable-builtin-mcps",
            "--no-auto-update",
            "--no-ask-user",
        ] {
            assert!(
                args.iter().any(|a| a == flag),
                "missing blast-radius flag {flag}: {args:?}"
            );
        }
        // CLI 1.0.117 refuses `--no-remote` and exits before the run starts.
        assert!(!args.iter().any(|a| a == "--no-remote"), "argv: {args:?}");

        // D2: the charter rides on stdin — no `-p`, no positional prompt word.
        assert!(
            !args.iter().any(|a| a == "-p"),
            "the charter must be piped on stdin, never argv: {args:?}"
        );
        // D4/D5: omitted, not defaulted.
        assert!(!args.iter().any(|a| a == "--model"), "argv: {args:?}");
        assert!(!args.iter().any(|a| a == "--effort"), "argv: {args:?}");

        // D8: each token var is REMOVED (present in the env delta as `None`).
        for key in ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
            let removed = cmd.get_envs().any(|(k, v)| k == key && v.is_none());
            assert!(removed, "{key} should be removed on the child");
        }

        // The persisted side of "unchanged": the new escape-hatch field must not
        // start serializing into every settings file.
        assert_eq!(
            serde_json::to_string(&crate::CopilotSettings::default()).unwrap(),
            "{}"
        );
    }

    /// Every session, the one-shot ones included, denies each forge write in
    /// the prefix form the CLI matches, and denies nothing else.
    #[test]
    fn every_session_denies_the_forge_writes() {
        let run = build_copilot_command(
            "id",
            ModelChoice {
                model: None,
                effort: None,
            },
            Path::new("/repo"),
            true,
            &[],
        );
        let one_shot = build_copilot_init_command(None, Path::new("/repo"), &[]);
        for cmd in [run, one_shot] {
            let denies: Vec<String> = argv(&cmd)
                .into_iter()
                .filter(|a| a.starts_with("--deny-tool"))
                .collect();
            let mut want = vec!["--deny-tool=shell(git push:*)".to_owned()];
            for verb in [
                "create", "edit", "ready", "reopen", "review", "comment", "merge", "close",
            ] {
                want.push(format!("--deny-tool=shell(gh pr {verb}:*)"));
            }
            assert_eq!(denies, want);
        }
    }

    #[test]
    fn build_command_passes_model_when_some() {
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: Some("claude-sonnet-5"),
                effort: None,
            },
            Path::new("/repo"),
            false,
            &[],
        );
        let args = argv(&cmd);
        let i = args
            .iter()
            .position(|a| a == "--model")
            .expect("--model missing");
        assert_eq!(args[i + 1], "claude-sonnet-5");
        // The blast-radius flags survive a model override.
        assert!(args.iter().any(|a| a == "--no-ask-user"), "argv: {args:?}");
        assert!(!args.iter().any(|a| a == "--effort"), "argv: {args:?}");
    }

    /// D5: an effort that reached here is already clamped — it rides the argv as
    /// the pair `--effort <level>`, and the blast-radius flags survive it.
    #[test]
    fn build_command_passes_effort_when_some() {
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: Some("gpt-5-mini"),
                effort: Some("high"),
            },
            Path::new("/repo"),
            false,
            &[],
        );
        let args = argv(&cmd);
        let i = args
            .iter()
            .position(|a| a == "--effort")
            .expect("--effort missing");
        assert_eq!(args[i + 1], "high");
        assert!(args.iter().any(|a| a == "--no-ask-user"), "argv: {args:?}");
    }

    /// D7's escape hatch drops exactly ONE flag — the other four blast-radius
    /// flags are not negotiable.
    #[test]
    fn escape_hatch_drops_disable_builtin_mcps_from_argv() {
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: None,
                effort: None,
            },
            Path::new("/repo"),
            true,
            &[],
        );
        let args = argv(&cmd);
        assert!(
            !args.iter().any(|a| a == "--disable-builtin-mcps"),
            "the hatch must give the builtin MCP surface back: {args:?}"
        );
        for flag in ["--no-remote-export", "--no-auto-update", "--no-ask-user"] {
            assert!(
                args.iter().any(|a| a == flag),
                "the hatch must not widen {flag}: {args:?}"
            );
        }
    }

    /// D12: one `--attachment <path>` per image, in order, alongside the D7
    /// blast-radius flags.
    #[test]
    fn build_command_attaches_each_image() {
        let images = [PathBuf::from("/t/a.png"), PathBuf::from("/t/b.png")];
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: None,
                effort: None,
            },
            Path::new("/repo"),
            false,
            &images,
        );
        let args = argv(&cmd);
        assert_attaches_both_images(&args);
        assert!(args.iter().any(|a| a == "--no-ask-user"), "argv: {args:?}");
    }

    /// D12: an empty slice emits no `--attachment` at all.
    #[test]
    fn build_command_no_images_emits_no_attachment_flag() {
        let cmd = build_copilot_command(
            "s1",
            ModelChoice {
                model: None,
                effort: None,
            },
            Path::new("/repo"),
            false,
            &[],
        );
        let args = argv(&cmd);
        assert!(!args.iter().any(|a| a == "--attachment"), "argv: {args:?}");
    }

    /// The one-shot builder shares the run builder's env hygiene and flags (AC 4):
    /// same D7 blast-radius flags, same D8 token scrub, no `-p`/`--model`/`--effort`
    /// when unrequested.
    #[test]
    fn init_command_shares_run_hygiene_and_flags() {
        let cmd = build_copilot_init_command(None, Path::new("/repo"), &[]);
        assert_eq!(stem(&cmd), "copilot");

        for key in ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
            let removed = cmd.get_envs().any(|(k, v)| k == key && v.is_none());
            assert!(removed, "{key} should be removed on the one-shot child");
        }

        let args = argv(&cmd);
        for flag in [
            "--no-remote-export",
            "--disable-builtin-mcps",
            "--no-auto-update",
            "--no-ask-user",
        ] {
            assert!(
                args.iter().any(|a| a == flag),
                "missing blast-radius flag {flag}: {args:?}"
            );
        }
        let i = args
            .iter()
            .position(|a| a == "--output-format")
            .expect("--output-format missing");
        assert_eq!(args[i + 1], "json");

        assert!(!args.iter().any(|a| a == "-p"), "argv: {args:?}");
        assert!(!args.iter().any(|a| a == "--model"), "argv: {args:?}");
        assert!(!args.iter().any(|a| a == "--effort"), "argv: {args:?}");
    }

    /// Each of the two test images rides its own `--attachment`, in order.
    fn assert_attaches_both_images(args: &[String]) {
        assert_eq!(
            args.iter().filter(|a| *a == "--attachment").count(),
            2,
            "argv: {args:?}"
        );
        let attached: Vec<&str> = args
            .iter()
            .zip(args.iter().skip(1))
            .filter(|(flag, _)| *flag == "--attachment")
            .map(|(_, path)| path.as_str())
            .collect();
        assert_eq!(attached, ["/t/a.png", "/t/b.png"], "argv: {args:?}");
    }

    /// D12: the one-shot builder forwards images just like the run builder.
    #[test]
    fn init_command_attaches_each_image() {
        let images = [PathBuf::from("/t/a.png"), PathBuf::from("/t/b.png")];
        let cmd = build_copilot_init_command(None, Path::new("/repo"), &images);
        let args = argv(&cmd);
        assert_attaches_both_images(&args);
    }

    /// ADR-0040 C1: the binary is resolved through `resolve_program`, which honours
    /// the platform's `.exe`/shim lookup — naming the bare binary in a `Command`
    /// constructor fails on Windows for a `.cmd` shim and bypasses any override.
    /// The guard string is assembled from fragments so this assertion cannot match
    /// itself.
    // pin: the copilot binary is named only through resolve_program —
    // a direct name runs the same on a test machine, so no behavior test sees it.
    #[test]
    fn no_direct_command_new() {
        assert!(
            !include_str!("command.rs").contains(concat!("Command::", "new(\"copilot\")")),
            "resolve_program is the only way to name the binary"
        );
    }
}
