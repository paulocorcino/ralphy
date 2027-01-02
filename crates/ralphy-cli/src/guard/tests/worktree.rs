//! `git worktree` is judged by its subcommand and its target, and
//! Codex reads a denial as a JSON block line.

use std::process::ExitCode;

use ralphy_core::settings::Settings;
use ralphy_core::Workspace;

use super::*;

/// A fresh git repository, and the guard context of a session at its root.
fn repo() -> (tempfile::TempDir, GuardContext) {
    let dir = tempfile::tempdir().unwrap();
    let out = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "git init: {out:?}");
    let ctx = GuardContext {
        cwd: normalise_path(dir.path()),
        ..ctx()
    };
    (dir, ctx)
}

fn is_denied(cmd: &str, ctx: &GuardContext) -> bool {
    matches!(
        evaluate_guard("Bash", &bash(cmd), ctx),
        GuardDecision::Deny(_)
    )
}

#[test]
fn git_worktree_is_judged_by_subcommand() {
    let (_dir, ctx) = repo();
    // (command, denied)
    let rows = [
        ("git worktree list", false),
        ("git worktree add .claude/worktrees/x", false),
        ("git worktree add ../x", true),
        ("git worktree add C:/x", true),
        ("git worktree move x .claude/worktrees/y", false),
        ("git worktree move -f x ../y", true),
        ("git worktree prune", false),
    ];
    for (cmd, denied) in rows {
        assert_eq!(is_denied(cmd, &ctx), denied, "{cmd}");
    }
}

/// A removal runs unless it is forced or the tree holds a linked folder,
/// which git on Windows would follow into the primary.
#[test]
fn a_remove_is_refused_when_forced_or_when_the_tree_holds_a_link() {
    let (dir, ctx) = repo();
    let root = dir.path();
    std::fs::write(root.join(".gitignore"), "node_modules/\n").unwrap();
    std::fs::create_dir(root.join("node_modules")).unwrap();
    for tree in ["plain", "shared"] {
        std::fs::create_dir_all(root.join(".claude/worktrees").join(tree)).unwrap();
    }
    let share = ralphy_core::settings::WorktreeSettings {
        share: vec!["node_modules".into()],
        ..Default::default()
    };
    let shared = root.join(".claude/worktrees/shared");
    let warnings = ralphy_core::checkouts::carry_over(root, &shared, &share);
    assert!(warnings.is_empty(), "{warnings:?}");
    // (command, denied)
    let rows = [
        ("git worktree remove .claude/worktrees/plain", false),
        ("git worktree remove ../outside-and-gone", true),
        ("git worktree remove --force .claude/worktrees/plain", true),
        ("git worktree remove -ff .claude/worktrees/plain", true),
        ("git worktree remove .claude/worktrees/shared", true),
        ("git worktree remove -- .claude/worktrees/plain", false),
    ];
    for (cmd, denied) in rows {
        assert_eq!(is_denied(cmd, &ctx), denied, "{cmd}");
    }
}

/// A full path names one folder wherever the shell is, so it is judged after a
/// `cd`; a relative one is refused there. Each refusal says its own reason.
#[test]
fn a_full_path_is_judged_after_a_cd_and_a_refusal_says_why() {
    let (dir, ctx) = repo();
    let ctx = GuardContext {
        scope: GuardScope::Worktree,
        ..ctx
    };
    std::fs::create_dir_all(dir.path().join(".claude/worktrees/x")).unwrap();
    let tree = format!("{}/.claude/worktrees/x", ctx.cwd);
    let outside = format!("{}/../y", ctx.cwd);
    // (command, a part of the reason, or none when it runs)
    let rows = [
        (format!("cd sub; git worktree remove {tree}"), None),
        (format!("cd sub && git worktree add {tree}-new"), None),
        (format!("cd sub; git -C {tree} worktree add ../z"), None),
        (
            format!("cd sub; git worktree add {outside}"),
            Some("outside the project"),
        ),
        (
            format!("cd sub; git worktree remove --force {tree}"),
            Some("--force"),
        ),
        (
            "cd sub; git worktree remove .claude/worktrees/x".into(),
            Some("full path"),
        ),
        (
            format!("W={tree}; git worktree remove $W"),
            Some("full path"),
        ),
        ("git worktree lock x".into(), Some("cannot be judged")),
    ];
    for (cmd, why) in rows {
        match (evaluate_guard("Bash", &bash(&cmd), &ctx), why) {
            (GuardDecision::Allow, None) => {}
            (GuardDecision::Deny(reason), Some(why)) if reason.contains(why) => {}
            (got, _) => panic!("{cmd}: {got:?}, expected {why:?}"),
        }
    }
}

/// Every form of `git worktree` reaches the parser; what it cannot read is refused.
#[test]
fn every_form_of_git_worktree_is_read() {
    let (_dir, ctx) = repo();
    // (command, denied)
    let rows = [
        ("git worktree \"add\" ../x", true),
        ("git worktree \"add\" .claude/worktrees/x", false),
        ("git worktree 'prune'", false),
        ("git \"worktree\" add ../x", true),
        ("git worktree \\\nadd ../x", true),
        ("git worktree \\\nadd .claude/worktrees/x", false),
        ("git -C \"a b\" worktree remove x", true),
        ("git -C \"a b\" worktree add ../../x", true),
        ("git --git-dir .git worktree add ../x", true),
        ("git -c alias.w=worktree w add ../x", true),
        ("git worktree lock x", true),
        ("git worktree", true),
        ("bash -c \"git worktree add ../x", true),
        ("git log --grep worktree", false),
    ];
    for (cmd, denied) in rows {
        assert_eq!(is_denied(cmd, &ctx), denied, "{cmd}");
    }
}

/// A target the shell may expand is not resolved, so it is refused.
#[test]
fn an_add_target_the_shell_expands_is_refused() {
    let (_dir, ctx) = repo();
    let rows = [
        "git worktree add {..,x}/y",
        "git worktree add ('..'+'/x')",
        "git worktree add ..\\/x",
        "git -C .. worktree add C:x",
        "git worktree add .claude/worktrees/*",
    ];
    for cmd in rows {
        assert!(is_denied(cmd, &ctx), "{cmd}");
    }
}

#[test]
fn add_outside_is_allowed_when_the_repo_setting_is_on() {
    let (dir, ctx) = repo();
    assert!(is_denied("git worktree add ../x", &ctx), "setting off");
    let ws = Workspace::new(dir.path());
    let mut settings = Settings::default();
    settings.worktree.allow_outside = Some(true);
    settings.save(&ws).unwrap();
    assert!(!is_denied("git worktree add ../x", &ctx), "setting on");
}

#[test]
fn enter_worktree_is_allowed() {
    let payload = json!({
        "cwd": "/repo",
        "hook_event_name": "PreToolUse",
        "tool_name": "EnterWorktree",
        "tool_input": {"name": "x"},
    });
    assert_eq!(decide(&payload.to_string()), GuardDecision::Allow);
    let climbs = json!({"tool_name": "EnterWorktree", "tool_input": {"name": "../x"}});
    assert!(matches!(
        decide(&climbs.to_string()),
        GuardDecision::Deny(_)
    ));
}

#[test]
fn the_codex_answer_blocks_with_json_and_exit_zero() {
    let payload = json!({
        "cwd": "/repo",
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": {"command": "git worktree add ../x"},
    });
    let GuardDecision::Deny(reason) = decide(&payload.to_string()) else {
        panic!("git worktree add ../x was allowed");
    };
    let (line, code) = codex::reply(Some(&reason));
    let line = line.expect("a denial prints a line");
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["decision"], "block", "{line}");
    assert_eq!(answer["reason"], reason.as_str(), "{line}");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(codex::reply(None), (None, ExitCode::SUCCESS));
}

/// A console's guard refuses a tree outside the project and judges nothing
/// else: the safety rules and the file writes stay the operator's.
#[test]
fn the_console_scope_judges_only_the_worktree_rule() {
    let (_dir, ctx) = repo();
    let ctx = GuardContext {
        scope: GuardScope::Worktree,
        ..ctx
    };
    // (tool, input, denied)
    let rows = [
        ("Bash", bash("git worktree add ../x -b wt/x"), true),
        ("PowerShell", bash("git worktree add C:/elsewhere"), true),
        ("Bash", bash("bash -c \"git worktree add ../x\""), true),
        ("Bash", bash("git worktree add .claude/worktrees/x"), false),
        ("Bash", bash("git worktree list"), false),
        ("Bash", bash("git reset --hard HEAD~1"), false),
        ("Bash", bash("git push origin main"), false),
        ("Bash", bash("rm -rf /etc"), false),
        ("Write", json!({"file_path": "/repo/.env"}), false),
        ("EnterWorktree", json!({"name": "../x"}), true),
        ("EnterWorktree", json!({"name": "x"}), false),
    ];
    for (tool, input, denied) in rows {
        let got = evaluate_guard(tool, &input, &ctx);
        assert_eq!(
            matches!(got, GuardDecision::Deny(_)),
            denied,
            "{tool} {input}"
        );
    }
    let got = evaluate_guard("Bash", &bash("git worktree add ../x"), &ctx);
    let GuardDecision::Deny(reason) = got else {
        panic!("the add outside was allowed");
    };
    assert!(reason.contains("inside the project"), "{reason}");
}

/// Grok Build's own tool names reach the rules of the Claude tool that does the
/// same, and a tool call that cannot be read is refused.
#[test]
fn a_grok_tool_call_is_judged_by_the_rules_of_its_claude_tool() {
    let (dir, _ctx) = repo();
    let root = dir.path();
    let decide = |raw: &str| {
        let env = HookEnv {
            tool_dir: String::new(),
            temp_dir: String::new(),
            workflow: WorkflowRules::Apply,
            scope: GuardScope::All,
        };
        grok::decide(raw, None, env)
    };
    let run = |command: &str| json!({ "command": command });
    let file = |path: &str| json!({ "file_path": path, "content": "", "new_string": "" });
    let inside = root.join("a.txt");
    let inside = inside.to_str().unwrap();
    let protected = "/home/op/.env";
    // (tool, input, denied)
    let rows = [
        ("run_terminal_command", run("cargo test"), false),
        ("run_terminal_command", run("git push"), true),
        ("run_terminal_command", run("git worktree add ../x"), true),
        ("run_terminal_command", json!({}), true),
        ("a_new_tool", run("git push"), true),
        (
            "run_terminal_command",
            run("cd x; & \"C:/b/grok.exe\" login"),
            true,
        ),
        ("run_terminal_command", run("agent-host update"), true),
        (
            "run_terminal_command",
            run("git commit -m 'grok login'"),
            false,
        ),
        ("write", file(inside), false),
        ("write", file(protected), true),
        ("search_replace", file(protected), true),
    ];
    for (tool, input, denied) in rows {
        let payload = json!({ "tool_name": tool, "tool_input": input, "cwd": root });
        let got = decide(&payload.to_string());
        assert_eq!(got != GuardDecision::Allow, denied, "{payload}: {got:?}");
    }
    assert_ne!(decide("not JSON"), GuardDecision::Allow);
}

#[test]
fn a_grok_console_is_refused_only_a_worktree_outside_the_project() {
    let (dir, _ctx) = repo();
    // (command, denied)
    let rows = [
        ("git worktree add ../x", true),
        ("git worktree add .claude/worktrees/x", false),
        ("git push", false),
        ("grok login", false),
    ];
    for (command, denied) in rows {
        let payload = json!({
            "tool_name": "run_terminal_command",
            "tool_input": { "command": command },
            "cwd": dir.path(),
        });
        let env = HookEnv {
            tool_dir: String::new(),
            temp_dir: String::new(),
            workflow: WorkflowRules::Apply,
            scope: GuardScope::Worktree,
        };
        let got = grok::decide(&payload.to_string(), None, env);
        assert_eq!(got != GuardDecision::Allow, denied, "{command}: {got:?}");
    }
}
