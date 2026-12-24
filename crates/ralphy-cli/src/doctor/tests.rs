use std::path::Path;

use super::*;
use ralphy_daemon::telegram_state::{
    FleetTelegram, OffReason, PeerName, PeerTelegram, TelegramState,
};
use ralphy_proc_util::hook_form::HookCheck;

// pin: doctor finds OpenCode with the shared locator —
// agent_program reads the real machine and has no locator seam.
#[test]
fn doctor_finds_opencode_with_the_shared_locator() {
    let source = include_str!("probe.rs");
    let start = source
        .find("pub(crate) fn agent_program(")
        .expect("agent_program is defined");
    let rest = source.split_at(start).1;
    let end = rest
        .find(
            "
}",
        )
        .expect("agent_program has a closing brace");
    let body: String = rest.split_at(end).0.split_whitespace().collect();
    assert!(
        body.contains("Agent::OpenCode=>ralphy_proc_util::opencode::locate_opencode(),"),
        "agent_program must find OpenCode with `locate_opencode`: {body}"
    );
}

fn all_found() -> MachineFacts {
    MachineFacts {
        git: Some("git version 2.47.1".to_owned()),
        gh: Some("gh version 2.89.0 (2026-03-01)".to_owned()),
        gh_signed_in: true,
        python: Some("Python 3.12.4".to_owned()),
        agents: vec![(Agent::Claude, "2.1.0 (Claude Code)".to_owned())],
        antigravity_signed_in: None,
        cursor_login: None,
        linger: None,
        hooks: vec![(Agent::Claude, HookCheck::Ok)],
        telegram: None,
        shell_env: None,
        container_mode: None,
    }
}

fn line(report: &DoctorReport, name: &str) -> ToolLine {
    report
        .tools
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no {name} line in {report:?}"))
        .clone()
}

#[test]
fn each_tool_found_shows_its_version_and_nothing_is_missing() {
    let report = evaluate(&all_found(), false);
    assert_eq!(report.missing_required(), 0);
    let names: Vec<&str> = report.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "git",
            "gh",
            "python",
            "claude",
            "claude hooks",
            "container mode"
        ]
    );
    assert_eq!(
        line(&report, "git").version.as_deref(),
        Some("git version 2.47.1")
    );
    assert_eq!(
        line(&report, "claude").version.as_deref(),
        Some("2.1.0 (Claude Code)")
    );
}

#[test]
fn each_missing_required_tool_counts() {
    let rows: [(&str, MachineFacts, &str); 5] = [
        (
            "no git",
            MachineFacts {
                git: None,
                ..all_found()
            },
            "git",
        ),
        (
            "no gh",
            MachineFacts {
                gh: None,
                gh_signed_in: false,
                ..all_found()
            },
            "gh",
        ),
        (
            "gh signed out",
            MachineFacts {
                gh_signed_in: false,
                ..all_found()
            },
            "gh",
        ),
        (
            "no python",
            MachineFacts {
                python: None,
                ..all_found()
            },
            "python",
        ),
        (
            "no agent",
            MachineFacts {
                agents: vec![],
                ..all_found()
            },
            "agent CLI",
        ),
    ];
    for (case, facts, name) in rows {
        let report = evaluate(&facts, false);
        assert_eq!(report.missing_required(), 1, "{case}");
        assert!(!line(&report, name).ok, "{case}");
    }
}

#[test]
fn a_signed_out_gh_says_how_to_sign_in() {
    let report = evaluate(
        &MachineFacts {
            gh_signed_in: false,
            ..all_found()
        },
        false,
    );
    assert_eq!(line(&report, "gh").fix.as_deref(), Some("gh auth login"));
}

#[test]
fn lingering_warns_and_never_fails() {
    let off = evaluate(
        &MachineFacts {
            linger: Some(LingerRead(Some(false))),
            ..all_found()
        },
        false,
    );
    let linger = line(&off, "lingering");
    assert!(!linger.ok && !linger.required);
    assert_eq!(off.missing_required(), 0);
    assert_eq!(linger.text, linger_text(Some(false)));
    assert!(
        !evaluate(&all_found(), false)
            .tools
            .iter()
            .any(|t| t.tool == Tool::Linger),
        "no lingering line off Linux"
    );
    assert_eq!(parse_linger("Linger=yes\n"), Some(true));
    assert_eq!(parse_linger("Linger=no\n"), Some(false));
    assert_eq!(parse_linger("Failed to get user"), None);
}

/// `host add` reads this JSON on the host; its shape is the contract between
/// two versions of Ralphy.
#[test]
fn the_json_shape_is_pinned() {
    let report = evaluate(
        &MachineFacts {
            python: None,
            ..all_found()
        },
        false,
    );
    let json = serde_json::to_value(&report).expect("serializing");
    assert_eq!(
        json["tools"][2],
        serde_json::json!({
            "tool": "python",
            "name": "python",
            "ok": false,
            "required": true,
            "version": null,
            "text": "not found as `python` or `python3`",
            "fix": null,
        })
    );
    assert_eq!(
        json["tools"][4],
        serde_json::json!({
            "tool": "hooks",
            "name": "claude hooks",
            "ok": true,
            "required": false,
            "version": null,
            "text": "the hook command ran and wrote a status line",
            "fix": null,
        })
    );
    let back: DoctorReport = serde_json::from_value(json).expect("reading it back");
    assert_eq!(back, report);
}

fn two_agents(hooks: Vec<(Agent, HookCheck)>) -> MachineFacts {
    MachineFacts {
        agents: vec![
            (Agent::Claude, "2.1.0 (Claude Code)".to_owned()),
            (Agent::Codex, "codex-cli 0.9".to_owned()),
        ],
        hooks,
        ..all_found()
    }
}

#[test]
fn each_agent_has_a_hook_line() {
    let report = evaluate(&two_agents(vec![(Agent::Claude, HookCheck::Ok)]), false);
    let json = serde_json::to_value(&report).expect("serializing");
    let hooks: Vec<&serde_json::Value> = json["tools"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|t| t["tool"] == "hooks")
        .collect();
    let names: Vec<&str> = hooks.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["claude hooks", "codex hooks"]);
    assert!(hooks.iter().all(|t| t["required"] == false), "{hooks:?}");

    let none = evaluate(
        &MachineFacts {
            agents: vec![],
            hooks: vec![],
            ..all_found()
        },
        false,
    );
    assert!(
        !none.tools.iter().any(|t| t.tool == Tool::Hooks),
        "no agent, no hook line"
    );
}

#[test]
fn a_hook_line_warns_and_never_fails() {
    let rows = [
        (HookCheck::Ok, "[ok  ] claude hooks: the hook command ran"),
        (
            HookCheck::Failed {
                cause: "ralphy.exe did not start".to_owned(),
            },
            "[warn] claude hooks: ralphy.exe did not start",
        ),
        (
            HookCheck::NotChecked {
                reason: "Claude Code 2.1.100 runs a hook through a shell".to_owned(),
            },
            "[warn] claude hooks: not checked: Claude Code 2.1.100 runs a hook through a shell",
        ),
    ];
    for (check, want) in rows {
        let mut facts = two_agents(vec![(Agent::Claude, check)]);
        facts.agents.push((Agent::Cursor, "2026.12.15".to_owned()));
        let report = evaluate(&facts, false);
        assert_eq!(report.missing_required(), 0, "{want}");
        let mut out = Vec::new();
        print_report(&report, &mut out).expect("printing");
        let out = String::from_utf8(out).expect("utf-8");
        assert!(
            out.contains(want),
            "{want}
{out}"
        );
        assert!(
            out.contains("[ok  ] cursor hooks: no state source"),
            "an agent with no state source is ok: {out}"
        );
        assert!(out.contains("result: every required tool is here"), "{out}");
    }
    // A hook result that never came (the probe found no program) is not ok.
    let report = evaluate(&two_agents(vec![]), false);
    assert!(!line(&report, "claude hooks").ok);
}

#[test]
fn the_printed_report_tags_each_line_and_counts_the_missing() {
    let report = evaluate(
        &MachineFacts {
            python: None,
            ..all_found()
        },
        false,
    );
    let mut out = Vec::new();
    print_report(&report, &mut out).expect("printing");
    let out = String::from_utf8(out).expect("utf-8");
    assert!(out.contains("[ok  ] git: git version 2.47.1"), "{out}");
    assert!(out.contains("[miss] python:"), "{out}");
    assert!(out.contains("result: 1 required tool(s) missing"), "{out}");
}

#[test]
fn a_missing_git_on_windows_says_how_to_install_it() {
    let facts = MachineFacts {
        git: None,
        ..all_found()
    };
    assert_eq!(
        line(&evaluate(&facts, true), "git").fix.as_deref(),
        Some("winget install --id Git.Git -e")
    );
    assert_eq!(line(&evaluate(&facts, false), "git").fix, None);
}

/// Codex gives its state through hooks: its doctor line is a hooks line
/// with the result of its own check, and the check runs the program and the
/// arguments a Codex console's hooks run.
#[test]
fn doctor_names_the_codex_state_source() {
    let rows = [
        (
            HookCheck::Ok,
            "[ok  ] codex hooks: the hook command ran and wrote a status line",
        ),
        (
            HookCheck::Failed {
                cause: "ralphy.exe exited with code 1".to_owned(),
            },
            "[warn] codex hooks: ralphy.exe exited with code 1",
        ),
    ];
    for (check, want) in rows {
        let report = evaluate(&two_agents(vec![(Agent::Codex, check)]), false);
        let codex = line(&report, "codex hooks");
        assert_eq!(codex.tool, Tool::Hooks);
        let mut out = Vec::new();
        print_report(&report, &mut out).expect("printing");
        let out = String::from_utf8(out).expect("utf-8");
        assert!(out.contains(want), "{want}\n{out}");
    }
    let hook = hook_command(Agent::Codex, Path::new("codex")).expect("Codex has hooks");
    let entry = hook.entry();
    assert_eq!(
        entry["args"],
        serde_json::json!(["hook", "status", "codex"])
    );
    assert!(hook_command(Agent::Cursor, Path::new("cursor-agent")).is_none());
    let kimi = hook_command(Agent::Kimi, Path::new("kimi")).map(|h| h.entry()["args"].clone());
    assert_eq!(kimi, Some(serde_json::json!(["hook", "status", "kimi"])));
    let copilot = hook_command(Agent::Copilot, Path::new("copilot")).expect("Copilot has hooks");
    assert_eq!(
        copilot.entry()["args"],
        serde_json::json!(["hook", "status", "copilot"])
    );
}

#[test]
fn the_agy_hook_check_runs_hook_status_antigravity() {
    let hook = hook_command(Agent::Antigravity, Path::new("agy")).expect("agy has hooks");
    assert_eq!(hook.form(), ralphy_proc_util::hook_form::HookForm::Exec);
    assert_eq!(
        hook.entry()["args"],
        serde_json::json!(["hook", "status", "antigravity"])
    );
}

/// `OpenCode`'s state comes from a plugin: there is no command to run, so the
/// doctor names the source and says how it is checked, as an `ok` line.
#[test]
fn doctor_names_the_opencode_state_source() {
    let facts = MachineFacts {
        agents: vec![(Agent::OpenCode, "1.19.0".to_owned())],
        hooks: Vec::new(),
        ..all_found()
    };
    let report = evaluate(&facts, false);
    let opencode = line(&report, "opencode hooks");
    assert_eq!(opencode.tool, Tool::Hooks);
    assert!(opencode.ok, "{opencode:?}");
    let mut out = Vec::new();
    print_report(&report, &mut out).expect("printing");
    let out = String::from_utf8(out).expect("utf-8");
    let want = "[ok  ] opencode hooks: a plugin; checked by its first line in each console";
    assert!(out.contains(want), "{want}\n{out}");
    assert!(hook_command(Agent::OpenCode, Path::new("opencode")).is_none());
}

#[test]
fn the_telegram_line_says_whether_this_machine_sends() {
    let rows = [
        (TelegramState::Off { why: None }, "off"),
        (
            TelegramState::off(OffReason::NotSetUp),
            "off: no bot is set up",
        ),
        (TelegramState::Sends, "sends from this machine"),
        (
            TelegramState::ThroughMain {
                main: "m".to_owned(),
            },
            "sends through the main daemon m",
        ),
    ];
    for (state, text) in rows {
        let report = evaluate(
            &MachineFacts {
                telegram: Some(FleetTelegram::alone(state)),
                ..all_found()
            },
            false,
        );
        let line = line(&report, "telegram");
        assert_eq!(line.text, text);
        assert!(line.ok && !line.required, "a fact, never a failure");
        assert_eq!(line.fix, None);
        assert_eq!(report.missing_required(), 0);
    }
}

/// A bot that cannot send is a warning with the command that fixes it, and
/// still no failure of doctor.
#[test]
fn a_telegram_bot_that_cannot_send_is_a_warning_with_its_fix() {
    for (why, text) in [
        (OffReason::NoChat, "off: the bot has no chat yet"),
        (
            OffReason::Unreadable,
            "off: the Telegram settings file cannot be read",
        ),
    ] {
        let report = evaluate(
            &MachineFacts {
                telegram: Some(FleetTelegram::alone(TelegramState::off(why))),
                ..all_found()
            },
            false,
        );
        let line = line(&report, "telegram");
        assert_eq!(line.text, text);
        assert!(!line.ok && !line.required, "{why:?}");
        assert_eq!(line.fix.as_deref(), Some("ralphy telegram setup"));
        assert_eq!(report.missing_required(), 0);
    }
}

/// The doctor of a main daemon names each peer: how it sends, by the main's
/// name, why one cannot, and which did not answer.
#[test]
fn the_telegram_lines_name_each_peer() {
    let peer = |name: &str, environment: &str| PeerName {
        daemon_id: format!("id-{environment}"),
        name: name.to_owned(),
        environment: environment.to_owned(),
    };
    let fleet = FleetTelegram {
        state: TelegramState::Sends,
        main_name: None,
        peers: vec![
            PeerTelegram {
                peer: peer("wsl-ubuntu", "WSL: Ubuntu-22.04"),
                state: TelegramState::ThroughMain {
                    main: "01MAIN".to_owned(),
                },
                main_name: Some("ralphy".to_owned()),
            },
            PeerTelegram {
                peer: peer("", "macOS 12"),
                state: TelegramState::off(OffReason::NoChat),
                main_name: None,
            },
        ],
        unanswered: vec![peer("vps-ralphy1", "Ubuntu 20.04")],
    };
    let report = evaluate(
        &MachineFacts {
            telegram: Some(fleet),
            ..all_found()
        },
        false,
    );
    let mut out = Vec::new();
    print_report(&report, &mut out).expect("the report");
    let out = String::from_utf8(out).expect("UTF-8");
    for want in [
        "[ok  ] telegram: sends from this machine",
        "[ok  ] telegram on wsl-ubuntu: sends through the main daemon ralphy",
        "[warn] telegram on macOS 12: off: the bot has no chat yet",
        "[ok  ] telegram on vps-ralphy1: the daemon did not answer",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert_eq!(report.missing_required(), 0);
}
