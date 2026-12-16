//! `ralphy vault shell`: the shell a new ADE console starts, with the fields of vault secrets as
//! variables and `RALPHY_VAULT`. Its output is not masked; its first line names the variables,
//! never a value.
// ADR-0092 D18.

use std::io::IsTerminal;
use std::path::Path;
use std::process::{Command, ExitCode};

use anyhow::{bail, Context, Result};
use serde_json::json;

use super::client::Daemon;
use super::run::{exit_code, warn_replaced, ChoiceArgs, Variable};

/// The variable that names the vault and the profile of the shell, for a prompt.
const VAULT_VARIABLE: &str = "RALPHY_VAULT";

pub(super) fn run(daemon: &Daemon, choice: &ChoiceArgs) -> Result<ExitCode> {
    if !std::io::stdin().is_terminal() {
        bail!("standard input is not a terminal: use `ralphy vault run -- COMMAND`");
    }
    let shell = ralphy_proc_util::default_shell();
    let program = Path::new(&shell)
        .file_name()
        .unwrap_or(&shell)
        .to_string_lossy()
        .into_owned();
    let payload = choice.payload(json!({ "shell": true, "program": program, "args": [] }));
    let reply = daemon.ask("vault.env", payload)?;
    let variables: Vec<Variable> = serde_json::from_value(super::at(&reply, "env").clone())
        .context("reading the variables of the daemon's reply")?;
    let repo = super::at(&reply, "repo")
        .as_str()
        .context("the daemon's reply names no repo")?;
    let profile = super::at(&reply, "profile").as_str();
    warn_replaced(&variables);
    outln!("{}", opening_line(repo, profile, &variables));
    let vault = profile.map_or_else(|| repo.to_owned(), |p| format!("{repo}/{p}"));
    let mut command = Command::new(&shell);
    command
        .envs(
            variables
                .iter()
                .filter_map(|v| Some((&v.name, v.value.as_ref()?))),
        )
        .env(VAULT_VARIABLE, vault);
    let status = ralphy_proc_util::run_in_this_terminal(&mut command)
        .with_context(|| format!("starting {program}"))?;
    Ok(exit_code(status.code()))
}

/// `Vault REPO · profile NAME · NAME, NAME`: the repo, the profile and each variable name.
fn opening_line(repo: &str, profile: Option<&str>, variables: &[Variable]) -> String {
    let names: Vec<&str> = variables.iter().map(|v| v.name.as_str()).collect();
    let names = if names.is_empty() {
        "no variable".to_owned()
    } else {
        names.join(", ")
    };
    match profile {
        Some(profile) => format!("Vault {repo} · profile {profile} · {names}"),
        None => format!("Vault {repo} · {names}"),
    }
}
