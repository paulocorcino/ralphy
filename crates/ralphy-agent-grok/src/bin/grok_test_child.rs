//! A fake Grok Build for `tests/agent.rs`. It answers `--version`, `inspect`,
//! `usage` and `models`, and plays a headless session. Like the real program,
//! it runs the prompt past the `UserPromptSubmit` hook of a new session, here
//! by reading the variable that the hook reads.
//!
//! The scenario is the text of `$GROK_HOME/scenario`: `done` (the default),
//! `plan`, `no_hook`, `signed_out`, `limit` or `used_up`. Each prompt is
//! recorded in `$GROK_HOME/prompts.log`, after the flag of its session.

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const LIMIT: &str = "Error: You've hit your usage limit: Premium gives you more Agent usage.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|arg| arg == name);
    if has("--version") {
        return say("grok 2.0.31 (fake)");
    }
    if has("inspect") {
        return say(r#"{"plugins":[{"name":"postman","enabled":true}]}"#);
    }
    let home = PathBuf::from(std::env::var_os("GROK_HOME").expect("the owned home is set"));
    let scenario = fs::read_to_string(home.join("scenario")).unwrap_or_default();
    if has("usage") {
        let percent = if scenario == "used_up" { 100 } else { 51 };
        return say(&format!(
            r#"{{"usedPercent":{percent},"resetsAt":"2027-01-08T16:27:39Z"}}"#
        ));
    }
    session(&args, &home, &scenario)
}

fn print(text: &str) {
    writeln!(std::io::stdout(), "{text}").expect("stdout");
}

fn say(text: &str) -> ExitCode {
    print(text);
    ExitCode::SUCCESS
}

fn fail(text: &str) -> ExitCode {
    writeln!(std::io::stderr(), "{text}").expect("stderr");
    ExitCode::FAILURE
}

fn session(args: &[String], home: &std::path::Path, scenario: &str) -> ExitCode {
    let value = |flag: &str| {
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1).cloned()
    };
    let resumed = value("--resume");
    let id = resumed.clone().or_else(|| value("--session-id"));
    let id = id.expect("every session has an id");
    let mut prompt = String::new();
    std::io::stdin()
        .read_to_string(&mut prompt)
        .expect("a prompt");
    let flag = if resumed.is_some() { "resume" } else { "new" };
    let first = prompt.lines().next().unwrap_or_default();
    append(home, &format!("{flag} {first}"));
    if scenario == "signed_out" {
        return fail("Error: Not signed in. To authenticate without a browser, run:");
    }
    print(&format!(
        r#"{{"type":"system","subtype":"init","session_id":"{id}","model":"grok-4.7"}}"#
    ));
    let proof = std::env::var("RALPHY_GUARD_PROOF").unwrap_or_default();
    if let Some((code, answer)) = proof.split_once(' ') {
        if scenario != "no_hook" && prompt.contains(code) {
            return fail(&format!(
                "Error: Prompt blocked by plugin/ralphy-guard/hooks: {answer}"
            ));
        }
    }
    if scenario == "limit" {
        return fail(LIMIT);
    }
    if scenario == "plan" {
        fs::write(".ralphy/plan.md", "# Plan\n\n- [ ] one step\n").expect("the plan");
    }
    finish(&id)
}

fn finish(id: &str) -> ExitCode {
    print(concat!(
        r#"{"type":"assistant","message":{"content":[{"type":"text","#,
        r#""text":"Finished.\nRALPHY_DONE_EXIT"}]}}"#
    ));
    let usage = concat!(
        r#"{"inputTokens":100,"outputTokens":7,"#,
        r#""cacheReadTokens":20,"cacheWriteTokens":0}"#
    );
    let head = r#""type":"result","subtype":"success","is_error":false"#;
    say(&format!(
        r#"{{{head},"session_id":"{id}","usage":{usage}}}"#
    ))
}

fn append(home: &std::path::Path, line: &str) {
    let log = home.join("prompts.log");
    let old = fs::read_to_string(&log).unwrap_or_default();
    fs::write(log, format!("{old}{line}\n")).expect("the log");
}
