//! The home Ralphy owns for its runs (ADR-0114 D5). The operator's Claude
//! plugins are turned off in it by name, because no variable covers them.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_adapter_support::SKILLS;
use serde::Deserialize;

use crate::command::Install;

/// How long `inspect --json` may take. It calls no model.
const INSPECT_LIMIT: Duration = Duration::from_secs(30);

/// What is read of `grok inspect --json`.
#[derive(Deserialize)]
struct Inspect {
    #[serde(default)]
    plugins: Vec<Plugin>,
}

#[derive(Deserialize)]
struct Plugin {
    name: String,
    enabled: bool,
}

/// Make the owned home ready for a run in `work_dir`: its config and Ralphy's skills.
pub(crate) fn prepare(install: &Install, work_dir: &Path) -> Result<()> {
    let home = &install.home;
    let plugins = enabled_plugins(&inspect(&install.program, work_dir)?)?;
    std::fs::create_dir_all(home).with_context(|| format!("creating {}", home.display()))?;
    write_if_changed(&home.join("config.toml"), config(&plugins).as_bytes())?;
    write_skills(&SKILLS, &home.join("skills"))
}

/// What the operator's own home loads in `work_dir`: no `GROK_HOME` is set.
fn inspect(program: &Path, work_dir: &Path) -> Result<String> {
    let mut cmd = Command::new(program);
    cmd.args(["inspect", "--json"])
        .current_dir(work_dir)
        .env("GROK_DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = ralphy_adapter_support::run_headless(cmd, "", INSPECT_LIMIT)
        .context("starting `grok inspect --json`")?;
    Ok(out.stdout)
}

/// The short names of the enabled plugins. The form `name@marketplace` does
/// nothing in `plugins.disabled` (measured with 2.0.31).
fn enabled_plugins(json: &str) -> Result<BTreeSet<String>> {
    let found: Inspect = serde_json::from_str(json)
        .context("reading the plugins that `grok inspect --json` lists")?;
    let enabled = found.plugins.into_iter().filter(|plugin| plugin.enabled);
    Ok(enabled.map(|plugin| plugin.name).collect())
}

/// The `config.toml` of the owned home. A JSON string is a TOML string too.
fn config(plugins: &BTreeSet<String>) -> String {
    let mut names = String::new();
    for name in plugins {
        let name = serde_json::Value::from(name.as_str());
        write!(names, "{name}, ").expect(crate::WRITE_TO_STRING);
    }
    let names = names.trim_end_matches(", ");
    format!("[features]\ncodebase_indexing = false\n\n[plugins]\ndisabled = [{names}]\n")
}

/// Write each file of `skills` under `dir`. Two runs may do this at once, so
/// nothing is removed first and a file with the same bytes stays.
fn write_skills(skills: &include_dir::Dir<'_>, dir: &Path) -> Result<()> {
    for file in skills.files() {
        write_if_changed(&dir.join(file.path()), file.contents())?;
    }
    skills.dirs().try_for_each(|sub| write_skills(sub, dir))
}

fn write_if_changed(path: &Path, content: &[u8]) -> Result<()> {
    if std::fs::read(path).is_ok_and(|old| old == content) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, content).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_enabled_plugins_are_turned_off_in_the_owned_home() {
        let json = r#"{"plugins":[
            {"name":"expo","enabled":false,"provides":{"skills":24}},
            {"name":"postman","enabled":true},
            {"name":"a \"quoted\" one","enabled":true}]}"#;
        let plugins = enabled_plugins(json).expect("the plugins");
        assert_eq!(
            config(&plugins),
            "[features]\ncodebase_indexing = false\n\n\
             [plugins]\ndisabled = [\"a \\\"quoted\\\" one\", \"postman\"]\n"
        );
        assert!(enabled_plugins("not json").is_err(), "never read as none");
    }

    #[test]
    fn the_reviewer_skill_is_in_the_owned_home() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let skill = dir.path().join("reviewer").join("SKILL.md");
        write_skills(&SKILLS, dir.path()).expect("the skills");
        let shipped = std::fs::read(&skill).expect("the skill");
        std::fs::write(&skill, "changed").expect("write");
        write_skills(&SKILLS, dir.path()).expect("the skills again");
        assert_eq!(std::fs::read(&skill).expect("the skill"), shipped);
    }
}
