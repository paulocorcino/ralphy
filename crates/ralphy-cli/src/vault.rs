//! `ralphy vault`: the vault of the checkout that holds the current folder, or the folder of
//! `--in`, through the daemon on this computer. The CLI never reads the vault or the key store
//! itself, never asks for the password, and never prints a hidden value.
// ADR-0092 D10–D14, D18.

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde_json::{json, Value};

mod client;
mod run;
mod shell;

use client::Daemon;

/// The commands of `ralphy vault`.
#[derive(Subcommand)]
pub(crate) enum VaultCommand {
    /// List the files and the secrets in the vault of this checkout.
    ///
    /// It shows names, kinds and variable names, never a value.
    List {
        /// Use the vault of the registered project that holds this folder.
        #[arg(long = "in", value_name = "FOLDER")]
        in_folder: Option<PathBuf>,
    },
    /// Show the fields of a secret, with the values of its text fields.
    ///
    /// The value of a hidden field is never shown.
    Show {
        /// The name of the secret.
        #[arg(value_name = "SECRET")]
        secret: String,
        /// Use the vault of the registered project that holds this folder.
        #[arg(long = "in", value_name = "FOLDER")]
        in_folder: Option<PathBuf>,
    },
    /// Run a command with the fields of vault secrets in its environment.
    ///
    /// The command gets the secrets of --profile and of each --secret; with neither, the secrets of
    /// the profile `dev`. Each field with a value is a variable named `<SECRET>_<FIELD>` in upper
    /// case, where each character that is not a letter or a digit is `_`, unless the field has its
    /// own variable name. In the output of the command, the value of each hidden field is replaced
    /// by ***. This stops an accident, not a command that encodes the value or writes it to a file.
    /// `ralphy vault run` exits with the exit code of the command.
    Run(run::RunArgs),
    /// Start your shell with the fields of vault secrets as variables.
    ///
    /// The shell gets the variables `run` would give, chosen by the same flags, and
    /// `RALPHY_VAULT=<repo>/<profile>`. Its output is not masked: you can print a value with
    /// `echo`. A program you start in the shell, such as an agent, gets every variable too.
    /// Standard input must be a terminal. `ralphy vault shell` exits with the exit code of the
    /// shell.
    Shell(run::ChoiceArgs),
    /// Set the value of a field of a secret. The value is read from stdin.
    ///
    /// For example: `printf %s "$TOKEN" | ralphy vault set github token`. A value given as
    /// an argument is refused, so it does not stay in the shell history. A new field is
    /// hidden unless you give `--text`. A field that exists keeps its kind.
    Set {
        /// The name of the secret. A new name makes a new secret.
        #[arg(value_name = "SECRET")]
        secret: String,
        /// The name of the field. A new name makes a new field.
        #[arg(value_name = "FIELD")]
        field: String,
        /// Make the field hidden: its value is never shown and is masked in `vault run`.
        #[arg(long, conflicts_with = "text")]
        hidden: bool,
        /// Store a new field as text: `vault show` prints its value and `vault run` does not
        /// mask it. A field that exists keeps its kind.
        #[arg(long)]
        text: bool,
        /// A value given here is refused: the value is read from stdin only.
        #[arg(hide = true, value_name = "VALUE")]
        value: Vec<String>,
        /// Use the vault of the registered project that holds this folder.
        #[arg(long = "in", value_name = "FOLDER")]
        in_folder: Option<PathBuf>,
    },
    /// Add a file of this checkout to the vault.
    Add {
        /// The path of the file, from the root of the checkout.
        #[arg(value_name = "PATH")]
        path: String,
        /// Use the vault of the registered project that holds this folder.
        #[arg(long = "in", value_name = "FOLDER")]
        in_folder: Option<PathBuf>,
    },
}

impl VaultCommand {
    /// The folder of `--in`, whose project's vault the command uses.
    fn in_folder(&self) -> Option<&Path> {
        match self {
            VaultCommand::List { in_folder }
            | VaultCommand::Show { in_folder, .. }
            | VaultCommand::Set { in_folder, .. }
            | VaultCommand::Add { in_folder, .. } => in_folder.as_deref(),
            VaultCommand::Run(args) => args.choice.in_folder.as_deref(),
            VaultCommand::Shell(choice) => choice.in_folder.as_deref(),
        }
    }
}

/// Runs a `ralphy vault` command; the exit code is the command's own for `run`.
pub(crate) fn run(command: VaultCommand) -> Result<ExitCode> {
    if let VaultCommand::Set {
        secret,
        field,
        value,
        ..
    } = &command
    {
        refuse_a_value_argument(secret, field, value)?;
    }
    let daemon = Daemon::on_this_computer(command.in_folder())?;
    match command {
        VaultCommand::List { .. } => list(&daemon)?,
        VaultCommand::Show { secret, .. } => show(&daemon, &secret)?,
        VaultCommand::Run(args) => return run::run(&daemon, &args),
        VaultCommand::Shell(choice) => return shell::run(&daemon, &choice),
        VaultCommand::Set {
            secret,
            field,
            hidden,
            text,
            ..
        } => set(&daemon, &secret, &field, kind_asked(hidden, text))?,
        VaultCommand::Add { path, .. } => add(&daemon, &path)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn list(daemon: &Daemon) -> Result<()> {
    let reply = daemon.ask("vault.list", json!({}))?;
    heading("Files", items(&reply, "entries"));
    for entry in items(&reply, "entries") {
        outln!("  {} ({})", field(entry, "path"), field(entry, "state"));
    }
    heading("Secrets", items(&reply, "secrets"));
    for secret in items(&reply, "secrets") {
        outln!("  {}", field(secret, "name"));
        for f in items(secret, "fields") {
            let value = if at(f, "set") == true {
                ""
            } else {
                "  (no value)"
            };
            let (name, kind, variable) = (field(f, "name"), field(f, "kind"), field(f, "variable"));
            outln!("    {name}  {kind}  {variable}{value}");
        }
    }
    Ok(())
}

fn heading(title: &str, list: &[Value]) {
    if list.is_empty() {
        outln!("{title}: none");
    } else {
        outln!("{title}:");
    }
}

fn show(daemon: &Daemon, secret: &str) -> Result<()> {
    let reply = daemon.ask("vault.show", json!({ "secret": secret }))?;
    let shown = at(&reply, "secret");
    outln!("{}", field(shown, "name"));
    for f in items(shown, "fields") {
        let (name, kind, variable) = (field(f, "name"), field(f, "kind"), field(f, "variable"));
        outln!("  {name}  {kind}  {variable}  {}", shown_value(f));
    }
    Ok(())
}

/// What `show` prints for the value of a field: a text value, never a hidden one.
fn shown_value(f: &Value) -> &str {
    match (
        at(f, "kind").as_str(),
        at(f, "set") == true,
        at(f, "value").as_str(),
    ) {
        (_, false, _) => "(no value)",
        (Some("text"), true, Some(value)) => value,
        _ => "(hidden)",
    }
}

/// A value given as an argument would stay in the shell history and the process list.
fn refuse_a_value_argument(secret: &str, field: &str, extra: &[String]) -> Result<()> {
    if extra.is_empty() {
        return Ok(());
    }
    bail!(
        "the value is read from stdin only, never from an argument: \
         write it to the input of `ralphy vault set {secret} {field}`"
    )
}

/// The `hidden` the daemon gets: `true` for `--hidden`, `false` for `--text`, else null, and
/// the daemon keeps the kind of a field that exists and hides a new one.
fn kind_asked(hidden: bool, text: bool) -> Option<bool> {
    match (hidden, text) {
        (true, _) => Some(true),
        (false, true) => Some(false),
        (false, false) => None,
    }
}

fn set(daemon: &Daemon, secret: &str, field: &str, hidden: Option<bool>) -> Result<()> {
    let value = read_value(std::io::stdin())?;
    let payload = json!({ "secret": secret, "field": field, "value": value, "hidden": hidden });
    daemon.ask("vault.set", payload)?;
    outln!("The field {field} of the secret {secret} is set.");
    Ok(())
}

/// The value on stdin, without the one line end that `echo` adds. A terminal is refused: the
/// value would show on the screen, and the command would wait for a person.
fn read_value(mut stdin: std::io::Stdin) -> Result<String> {
    if stdin.is_terminal() {
        bail!("the value is read from stdin: send it through a pipe, for example from a file");
    }
    let mut value = String::new();
    stdin
        .read_to_string(&mut value)
        .context("reading the value from stdin")?;
    let line_end = ["\r\n", "\n"].into_iter().find(|end| value.ends_with(end));
    let kept = value.len() - line_end.map_or(0, str::len);
    value.truncate(kept);
    Ok(value)
}

fn add(daemon: &Daemon, path: &str) -> Result<()> {
    daemon.ask("vault.add", json!({ "path": path }))?;
    outln!("{path} is in the vault.");
    Ok(())
}

fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    at(value, key).as_array().map_or(&[], Vec::as_slice)
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    at(value, key).as_str().unwrap_or("")
}

/// The member `key` of a reply, or null when it has none.
fn at<'a>(value: &'a Value, key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    value.get(key).unwrap_or(&NULL)
}
