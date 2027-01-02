//! What the Settings page shows and sends, against the CLI that stores it. The
//! page's own test (`ui-tests/wb-settings-contract.test.mjs`) proves that the
//! fixture is what the page does.
//!
//! Not covered: a CLI key that the page does not offer, a CLI range wider than
//! the page's, a new effort default in the run, and the difference between "no
//! default" and "the page claims none" (both are `null`). The CLI stores any
//! model name, so a wrong one passes.

use std::collections::BTreeMap;

use clap::Parser as _;
use serde_json::Value;

use super::test_support::{remove_scratch, tmp_ws};
use super::*;
use crate::run::{resolve_branch_mode, resolve_claude};

const CONTRACT: &str =
    include_str!("../../../ralphy-daemon/ui-tests/fixtures/settings/contract.json");

/// One key of the page.
#[derive(serde::Deserialize)]
struct Row {
    /// The value the page shows as the default; `None` when it claims none.
    default: Option<Value>,
    /// Each value the control sends with `config.set`.
    sends: Vec<String>,
}

fn contract() -> BTreeMap<String, Row> {
    serde_json::from_str(CONTRACT).expect("the contract fixture parses")
}

/// A value of the JSON view, in the words of `config set`.
fn words(value: &Value) -> String {
    if let Some(names) = value.as_array() {
        return names.iter().map(words).collect::<Vec<_>>().join(",");
    }
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// The encoding the daemon reads the files of `ws` with.
fn encoding_in_use(ws: &Workspace) -> String {
    let encoding = ralphy_daemon::textcodec::fallback_for(ws.repo_root());
    encoding.name().to_ascii_lowercase()
}

/// What Ralphy uses for `key` when nothing is set, from the code a run or the
/// daemon calls. `None`: Ralphy passes nothing and the agent chooses.
fn default_in_use(ws: &Workspace, key: &str) -> Option<Value> {
    let words = ["ralphy", "run"];
    let cli = crate::cli::Cli::try_parse_from(words).expect("a bare run parses");
    let crate::cli::Command::Run(args) = cli.command else {
        panic!("not a run command");
    };
    let core = Settings::load(ws).expect("an empty workspace has settings");
    let section: ClaudeSettings = core.agent_settings(ClaudeSettings::SECTION).unwrap();
    let claude = resolve_claude(&args, &section, &core);
    let effort = |stored: Option<String>| {
        let shared = parse_shared_effort(key, stored.as_deref()).expect("no effort is stored");
        resolve_effort(None, None, shared).map(Value::from)
    };
    match key {
        "queue.assignee" => {
            resolve_assignee(None, false, core.queue.assignee.as_deref()).map(Value::from)
        }
        "queue.trust_all_comments" => Some(resolve_switch(core.queue.trust_all_comments).into()),
        "base_branch" => Some(DEFAULT_BASE_BRANCH.into()),
        "branch_mode" => {
            let mode = resolve_branch_mode(&args, &core);
            let named = ["new", "current"]
                .into_iter()
                .find(|m| parse_branch_mode(m).unwrap() == mode);
            named.map(Value::from)
        }
        "runs.agent_push_i_understand_the_risk" => Some(core.runs.agent_push().into()),
        "worktree.allow_outside" => Some(core.worktree.allow_outside().into()),
        "files.encoding" => Some(encoding_in_use(ws).into()),
        "verify.require_verify_gate" => {
            Some(resolve_switch(core.verify.require_verify_gate).into())
        }
        "remote_control" => Some(claude.remote_control.into()),
        "claude.plan_model" => Some(claude.plan_model.into()),
        "claude.default_exec_model" => Some(claude.default_exec_model.into()),
        "claude.max_minutes_per_issue" => Some(claude.max_minutes_per_issue.into()),
        "claude.plan_effort" => effort(section.plan_effort),
        "claude.exec_effort" => effort(section.exec_effort),
        // The JSON view already holds the value in use: a switch of an agent
        // section, or a value that has no default in Ralphy.
        _ => {
            let view = config_json(ws).unwrap();
            view.get(key).cloned().filter(|value| !value.is_null())
        }
    }
}

/// Each value the page sends is stored and comes back as the same value, and
/// `unset` gives the default back.
#[test]
fn every_value_the_page_sends_is_stored_and_read_back() {
    let _g = crate::events::config::ENV_LOCK.lock().unwrap();
    let (ws, dir) = tmp_ws("contract-values");
    std::env::set_var("RALPHY_EVENTS_DIR", dir.join("store"));

    let empty = config_json(&ws).unwrap();
    let mut wrong = Vec::new();
    for (key, row) in contract() {
        for sent in &row.sends {
            if let Err(e) = set(&ws, &key, sent) {
                wrong.push(format!("{key} = {sent}: refused: {e}"));
                continue;
            }
            let read = words(&config_json(&ws).unwrap()[&key]);
            if read != *sent {
                wrong.push(format!("{key} = {sent}: read back as {read}"));
            }
            // The CLI stores any text here, and the daemon reads a name it does
            // not know as the default.
            let used = encoding_in_use(&ws);
            if key == "files.encoding" && used != *sent {
                wrong.push(format!("{key} = {sent}: the daemon uses {used}"));
            }
        }
        if !row.sends.is_empty() {
            unset(&ws, &key).unwrap();
            if config_json(&ws).unwrap()[&key] != empty[&key] {
                wrong.push(format!("{key}: unset does not give the empty value back"));
            }
        }
    }

    std::env::remove_var("RALPHY_EVENTS_DIR");
    remove_scratch(&dir);
    assert!(
        wrong.is_empty(),
        "the page and the CLI disagree:\n{}",
        wrong.join("\n")
    );
}

/// The default the page shows is the one Ralphy uses.
#[test]
fn every_default_the_page_shows_is_the_one_in_use() {
    let _g = crate::events::config::ENV_LOCK.lock().unwrap();
    let (ws, dir) = tmp_ws("contract-defaults");
    std::env::set_var("RALPHY_EVENTS_DIR", dir.join("store"));

    let rows = contract();
    assert!(rows.len() > 20, "the fixture lost its keys: {}", rows.len());
    let mut wrong = Vec::new();
    for (key, row) in &rows {
        let used = default_in_use(&ws, key);
        if used != row.default {
            wrong.push(format!(
                "{key}: the page shows {:?}, in use {used:?}",
                row.default
            ));
        }
    }

    std::env::remove_var("RALPHY_EVENTS_DIR");
    remove_scratch(&dir);
    assert!(wrong.is_empty(), "false defaults:\n{}", wrong.join("\n"));
}
