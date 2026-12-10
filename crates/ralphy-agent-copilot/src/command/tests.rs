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
        !include_str!("../command.rs").contains(concat!("Command::", "new(\"copilot\")")),
        "resolve_program is the only way to name the binary"
    );
}

/// A Copilot session never gets the flags that lift its path or its tool
/// limits: `--allow-all-tools` is the only broad grant, and the deny rules
/// stay in force.
#[test]
fn the_command_never_allows_all_paths() {
    let id = mint_session_id();
    let choice = ModelChoice {
        model: None,
        effort: None,
    };
    for builtin_mcps in [false, true] {
        let cmd = build_copilot_command(&id, choice, Path::new("/repo"), builtin_mcps, &[]);
        let args = argv(&cmd);
        for flag in ["--allow-all-paths", "--allow-all", "--yolo"] {
            assert!(!args.iter().any(|a| a == flag), "{flag}: {args:?}");
        }
    }
}
