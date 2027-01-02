use super::*;

#[test]
fn agent_commands_outside_run_strip_the_secret_tokens() {
    let parse = |args: &[&str]| {
        let matches = cli::command()
            .try_get_matches_from(args)
            .expect("the arguments parse");
        Cli::from_arg_matches(&matches).expect("a command").command
    };
    for name in ["triage", "init", "consolidate"] {
        assert!(
            agent_repo_outside_run(&parse(&["ralphy", name])).is_some(),
            "{name}"
        );
    }
    for name in ["run", "models", "usage"] {
        assert!(
            agent_repo_outside_run(&parse(&["ralphy", name])).is_none(),
            "{name}"
        );
    }
}

/// A run started from a marked console drops the mark; the guard keeps it.
#[test]
fn only_the_guard_hook_keeps_the_console_mark() {
    let parse = |args: &[&str]| {
        let matches = cli::command().try_get_matches_from(args).expect("parse");
        Cli::from_arg_matches(&matches).expect("a command").command
    };
    let guard = parse(&["ralphy", "hook", "guard", "--vendor", "antigravity"]);
    assert!(reads_the_console_mark(&guard));
    for args in [
        &["ralphy", "run"][..],
        &["ralphy", "hook", "status"],
        &["ralphy", "triage"],
    ] {
        assert!(!reads_the_console_mark(&parse(args)), "{args:?}");
    }
}

/// #237, #259: each one-shot dispatch arm of each vendor makes its REAL
/// call, asserted INSIDE the arm: a whole-file `contains` would pass on a
/// call that drifted into another vendor's arm of the same signature.
// pin: each one-shot arm calls its own vendor —
// the calls spawn the real vendor CLI, so no test can run them.
#[test]
fn every_vendor_one_shot_is_wired() {
    let sites = [
        (include_str!("init/run.rs"), "Agent::", "diagnose_repo("),
        (include_str!("init/issues.rs"), "Agent::", "draft_issues("),
        (include_str!("triage.rs"), "Agent::", "triage_issues("),
        (
            include_str!("main.rs"),
            "CliAgent::",
            "consolidate_knowledge(",
        ),
    ];
    let (variant, krate) = ("Antigravity", "antigravity");
    for (src, enum_path, verb) in sites {
        assert!(!src.contains(&format!("not yet wired for --agent {krate}")));
        // The arm, in whitespace-free text: from its `=>` to the next `=>`.
        let code: String = src.split_whitespace().collect();
        let arm = format!("{enum_path}{variant}=>");
        let call = format!("ralphy_agent_{krate}::{verb}");
        let start = code.find(&arm).unwrap_or_else(|| panic!("no {arm} arm"));
        let rest = code.split_at(start + arm.len()).1;
        let body = rest.split_at(rest.find("=>").unwrap_or(rest.len())).0;
        assert!(body.contains(&call), "expected {call} inside the {arm} arm");
    }
    // ADR-0086 D4: the model of a one-shot is the plan's own.
    let agent = <CliAgent as clap::ValueEnum>::from_str(krate, false).expect("a CLI agent");
    assert_eq!(consolidate_defaults(agent), (None, None), "{krate}");
}
