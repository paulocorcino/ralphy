//! The examples of `llms.txt` and of every `--help`: their form, that each one
//! parses with the real command, and that shown output has real fields.

use std::collections::BTreeSet;

use super::guide::visible_commands;
use crate::guide::GUIDE;

/// One example: where it is, its task line, and its command line.
struct Found {
    place: String,
    task: Option<String>,
    line: String,
}

/// The examples in the shell code blocks of `llms.txt`. A line that is not
/// a `# task` line is a command line; it keeps the task line above it, if any.
fn guide_examples() -> Vec<Found> {
    let mut found = Vec::new();
    let mut in_shell = false;
    let mut task = None;
    for line in GUIDE.lines() {
        if let Some(lang) = line.strip_prefix("```") {
            in_shell = !in_shell && lang == "sh";
            task = None;
            continue;
        }
        if in_shell {
            collect(&mut found, &mut task, "llms.txt", line.trim());
        }
    }
    found
}

/// The examples in the `--help` of every visible command.
fn help_examples() -> Vec<Found> {
    let mut found = Vec::new();
    for (path, mut cmd) in visible_commands() {
        let help = cmd.render_long_help().to_string();
        let Some((_, section)) = help.split_once("Examples:\n") else {
            continue;
        };
        let mut task = None;
        for line in section.lines() {
            collect(
                &mut found,
                &mut task,
                &format!("ralphy {path} --help"),
                line.trim(),
            );
        }
    }
    found
}

fn collect(found: &mut Vec<Found>, task: &mut Option<String>, place: &str, line: &str) {
    if line.is_empty() {
        return;
    }
    match line.strip_prefix("# ") {
        Some(text) => *task = Some(text.to_owned()),
        None => found.push(Found {
            place: place.to_owned(),
            task: task.take(),
            line: line.to_owned(),
        }),
    }
}

fn all_examples() -> Vec<Found> {
    let mut found = guide_examples();
    found.extend(help_examples());
    found
}

/// The `ralphy` command of an example line, without what a pipe feeds it.
fn ralphy_argv(line: &str) -> Option<Vec<String>> {
    let at = line.find("ralphy ")?;
    let command = line.get(at..)?;
    let command = command.split(" | ").next()?;
    shlex::split(command)
}

#[test]
fn every_example_parses_with_the_real_command() {
    let examples = all_examples();
    assert!(!examples.is_empty(), "llms.txt has examples");
    let mut wrong = Vec::new();
    for ex in &examples {
        let Some(argv) = ralphy_argv(&ex.line) else {
            wrong.push(format!("{}: no ralphy command: {}", ex.place, ex.line));
            continue;
        };
        if let Err(e) = super::command().try_get_matches_from(&argv) {
            wrong.push(format!("{}: {}: {}", ex.place, ex.line, e.kind()));
        }
    }
    assert!(
        wrong.is_empty(),
        "examples that do not parse:\n{}",
        wrong.join("\n")
    );
}

/// The text that tells which shell a line is for, at the end of its task.
const SHELLS: [&str; 2] = [" (PowerShell 7)", " (POSIX shell)"];

/// A line that the two shells read in two ways names its shell in its task,
/// and the same task is shown for the other shell too.
fn shell_problem(ex: &Found, tagged: &BTreeSet<(String, usize)>) -> Option<String> {
    let task = ex.task.as_deref()?;
    let shell = SHELLS.iter().position(|tag| task.ends_with(tag));
    let differs = ex.line.contains(['$', '`', '{', '<', '>', '%', '&', ';'])
        || ex.line.split_whitespace().any(|word| word.starts_with('@'));
    match shell {
        None if differs => Some("a line for one shell names it".to_owned()),
        Some(i) => {
            let base = task.strip_suffix(SHELLS[i]).unwrap_or(task).to_owned();
            let other = (base, 1 - i);
            (!tagged.contains(&other)).then(|| format!("no line for the other shell: {task}"))
        }
        None => None,
    }
}

#[test]
fn every_example_is_a_task_line_then_one_command() {
    let examples = all_examples();
    let tagged: BTreeSet<(String, usize)> = examples
        .iter()
        .filter_map(|ex| ex.task.as_deref())
        .filter_map(|task| {
            let i = SHELLS.iter().position(|tag| task.ends_with(tag))?;
            Some((task.strip_suffix(SHELLS[i])?.to_owned(), i))
        })
        .collect();
    let mut wrong = Vec::new();
    for ex in &examples {
        if ex.task.is_none() {
            wrong.push(format!("{}: no task line above: {}", ex.place, ex.line));
        }
        if let Some(problem) = shell_problem(ex, &tagged) {
            wrong.push(format!("{}: {problem}: {}", ex.place, ex.line));
        }
    }
    assert!(
        wrong.is_empty(),
        "examples out of form:\n{}",
        wrong.join("\n")
    );
}

/// The JSON that `llms.txt` shows after `ralphy issues --format json` uses
/// only the keys of the elements the command prints.
#[test]
fn the_issues_json_of_the_guide_has_only_printed_fields() {
    let (before, after) = GUIDE.split_once("```json\n").expect("llms.txt shows JSON");
    let last_block = before.rsplit("```sh").next().unwrap_or_default();
    assert!(
        last_block.contains("ralphy issues --format json"),
        "the JSON follows the issues examples"
    );
    let (json, _) = after.split_once("```").expect("the JSON block ends");
    let shown: serde_json::Value = serde_json::from_str(json).expect("the shown JSON parses");
    let element = ralphy_core::IssueView {
        number: 1,
        title: String::new(),
        labels: Vec::new(),
        queue_status: ralphy_core::QueueStatus::Eligible,
        skip_reason: None,
        blocked_by: Vec::new(),
        position: None,
    };
    let printed = serde_json::to_value(element).expect("an IssueView serializes");
    let printed = printed.as_object().expect("an element is an object");
    let items = shown.as_array().expect("the list is an array");
    assert!(!items.is_empty(), "the guide shows one element");
    for item in items {
        for key in item.as_object().expect("an element is an object").keys() {
            assert!(
                printed.contains_key(key),
                "`{key}` is not printed by issues"
            );
        }
    }
}

/// Every visible command with no visible subcommand shows examples in
/// `--help`, and `-h` stays short. Every table names a visible command.
#[test]
fn every_visible_leaf_command_has_examples_in_its_long_help() {
    let commands = visible_commands();
    let mut wrong = Vec::new();
    for (path, mut cmd) in commands.clone() {
        let is_leaf = !commands
            .iter()
            .any(|(other, _)| other.starts_with(&format!("{path} ")));
        let long = cmd.render_long_help().to_string();
        let short = cmd.render_help().to_string();
        if is_leaf && !long.contains("Examples:") {
            wrong.push(format!("ralphy {path} --help has no examples"));
        }
        if short.contains("Examples:") {
            wrong.push(format!("ralphy {path} -h shows the examples"));
        }
    }
    let paths: BTreeSet<&str> = commands.iter().map(|(path, _)| path.as_str()).collect();
    for table in crate::cli::examples::TABLES {
        for (path, _) in table {
            if !paths.contains(path) {
                wrong.push(format!(
                    "examples for `{path}`, which is not a visible command"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
