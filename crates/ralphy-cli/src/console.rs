//! `ralphy console`: the consoles of this computer's daemon and the processes
//! in each one, read from the daemon (`GET /api/consoles`), and the survey of them.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use serde::Deserialize;

use crate::output::Format;

mod act;
mod auto_sleep;
mod format;
mod survey;

/// How long the daemon has to answer: it samples the processes first.
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// The exit code when the console that was named is not on the daemon.
const UNKNOWN_CONSOLE: u8 = 2;

/// The exit code of a verb that acts, asked from inside a console.
const INSIDE_A_CONSOLE: u8 = 2;

#[derive(Subcommand)]
pub(crate) enum ConsoleCommand {
    /// List the consoles of this computer's daemon.
    ///
    /// Each line has the console's id, name, agent, container mode, the
    /// number of processes in it, and the memory they use.
    List(ListArgs),
    /// Show one console.
    ///
    /// The console is its id or its name.
    Show(ConsoleArgs),
    /// List the processes of one console.
    ///
    /// The console is its id or its name. Each process says if it is part of
    /// the agent or work the agent left running.
    Processes(ConsoleArgs),
    /// End the processes of a console and keep its conversation.
    ///
    /// The console is its id or its name. It asks first when something may be
    /// lost, such as the conversation of an agent that cannot continue it. It
    /// runs only from your own terminal, not from inside a console.
    Deactivate(act::ActArgs),
    /// Start an inactive console again, on the same conversation.
    ///
    /// The console is its id or its name. It runs only from your own
    /// terminal, not from inside a console.
    Continue(act::ContinueArgs),
    /// Start a new conversation in a console.
    ///
    /// The console is its id or its name. It ends what runs in the console,
    /// and asks first when an agent runs or a conversation can continue. It
    /// runs only from your own terminal, not from inside a console.
    New(act::ActArgs),
    /// Record the processes and memory of each console, once a minute.
    ///
    /// The survey records only while it is on. `on` and `off` run only from
    /// your own terminal, not from inside a console.
    #[command(subcommand)]
    Survey(survey::SurveyCommand),
    /// Put idle agent consoles to sleep after a time you choose.
    ///
    /// The daemon ends the processes of an agent console that is idle for the
    /// chosen time, and keeps its conversation. It is off at first. `on` and
    /// `off` run only from your own terminal, not from inside a console.
    #[command(subcommand)]
    AutoSleep(auto_sleep::AutoSleepCommand),
}

#[derive(Args)]
pub(crate) struct ListArgs {
    /// The form of the answer: a table, or the JSON the daemon gave.
    #[arg(long, value_enum, default_value_t)]
    format: Format,
}

#[derive(Args)]
pub(crate) struct ConsoleArgs {
    /// The id or the name of the console.
    console: String,
    /// The form of the answer: text, or the JSON the daemon gave.
    #[arg(long, value_enum, default_value_t)]
    format: Format,
}

/// The body of `GET /api/consoles`.
#[derive(Debug, Deserialize)]
struct Reply {
    consoles: Vec<Console>,
}

#[derive(Debug, Deserialize)]
struct Console {
    id: u64,
    repo: String,
    agent: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    processes: Option<Processes>,
    #[serde(default)]
    rows: Vec<Row>,
}

#[derive(Debug, Deserialize)]
struct Processes {
    mode: String,
    count: u32,
    complete: bool,
    memory: Option<u64>,
    commit: Option<u64>,
    cpu_ms: Option<u64>,
    work: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct Row {
    pid: u32,
    exe: Option<String>,
    parent: Option<u32>,
    kind: String,
    memory: Option<u64>,
    cpu_ms: Option<u64>,
    left_at: Option<u64>,
}

/// Reads one path of the daemon as JSON.
type Reader<'a> = &'a dyn Fn(&str) -> Result<serde_json::Value>;

pub(crate) fn run(cmd: &ConsoleCommand) -> Result<ExitCode> {
    let code = execute(
        &read_from_daemon,
        cmd,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )?;
    Ok(ExitCode::from(code))
}

fn read_from_daemon(path: &str) -> Result<serde_json::Value> {
    let store = ralphy_daemon::auth::store_dir()?;
    let port = crate::daemon::daemon_port(&store);
    if !crate::daemon::describe::answers(&store, port) {
        bail!("no daemon answers on this computer");
    }
    crate::doctor::read_daemon_json(port, path, READ_TIMEOUT)
}

/// Sends one verb to the daemon and gives its reply.
type Asker<'a> = &'a dyn Fn(&str, &serde_json::Value) -> Result<serde_json::Value>;

fn ask_the_daemon(verb: &str, payload: &serde_json::Value) -> Result<serde_json::Value> {
    let store = ralphy_daemon::auth::store_dir()?;
    let port = crate::daemon::daemon_port(&store);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(READ_TIMEOUT))
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = agent.post(&format!("http://127.0.0.1:{port}/api/command"));
    if let Some(token) = ralphy_daemon::auth::effective_token()?.filter(|t| !t.is_empty()) {
        req = req.header("Authorization", &format!("Bearer {token}"));
    }
    let body = serde_json::json!({ "id": 1, "verb": verb, "payload": payload });
    let mut resp = req
        .send_json(&body)
        .context("asking the daemon on this computer")?;
    if resp.status().as_u16() != 200 {
        bail!(
            "the daemon on this computer answered {}",
            resp.status().as_u16()
        );
    }
    let reply: serde_json::Value = resp.body_mut().read_json().context("reading the reply")?;
    if reply.get("status").and_then(serde_json::Value::as_str) != Some("ok") {
        bail!(
            "{}",
            reply
                .get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("the daemon refused")
        );
    }
    Ok(reply)
}

/// Runs `cmd` and returns the exit code.
fn execute(
    read: Reader<'_>,
    cmd: &ConsoleCommand,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<u8> {
    match cmd {
        ConsoleCommand::List(args) => list(read, args.format, out).map(|()| 0),
        ConsoleCommand::Show(args) => one(read, args, false, out, err),
        ConsoleCommand::Processes(args) => one(read, args, true, out, err),
        ConsoleCommand::Deactivate(args) => act::run(act::Act::Deactivate(args), out, err),
        ConsoleCommand::Continue(args) => act::run(act::Act::Continue(args), out, err),
        ConsoleCommand::New(args) => act::run(act::Act::New(args), out, err),
        ConsoleCommand::Survey(cmd) => survey::run(cmd, out, err),
        ConsoleCommand::AutoSleep(cmd) => auto_sleep::run(cmd, out, err),
    }
}

/// The console this process runs in, when it runs in one.
fn console_of_this_process() -> Option<String> {
    std::env::var(ralphy_daemon::session::CONSOLE_ID_ENV).ok()
}

/// The exit code of a verb that acts, asked from inside `console`: an agent
/// never acts on the operator's consoles. `None` outside a console.
fn refuse_inside_a_console(console: Option<&str>, err: &mut impl Write) -> Result<Option<u8>> {
    if console.is_none() {
        return Ok(None);
    }
    writeln!(
        err,
        "run this from your own terminal, not from inside a console"
    )?;
    Ok(Some(INSIDE_A_CONSOLE))
}

fn parse(body: serde_json::Value) -> Result<Reply> {
    serde_json::from_value(body).context("reading the daemon's list of consoles")
}

fn list(read: Reader<'_>, format: Format, out: &mut impl Write) -> Result<()> {
    let body = read("/api/consoles")?;
    match format {
        Format::Json => writeln!(out, "{body}")?,
        Format::Text => {
            let reply = parse(body)?;
            if reply.consoles.is_empty() {
                writeln!(out, "no console is open")?;
            } else {
                write!(out, "{}", format::list_table(&reply.consoles))?;
            }
        }
    }
    Ok(())
}

/// The console of `key`: its id, else its name.
fn find<'a>(consoles: &'a [Console], key: &str) -> Option<&'a Console> {
    let id = key.parse::<u64>().ok();
    consoles
        .iter()
        .find(|c| id == Some(c.id))
        .or_else(|| consoles.iter().find(|c| c.name.as_deref() == Some(key)))
}

fn one(
    read: Reader<'_>,
    args: &ConsoleArgs,
    rows: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<u8> {
    let listed = parse(read("/api/consoles")?)?;
    let Some(found) = find(&listed.consoles, &args.console) else {
        writeln!(err, "no console {:?} on this daemon", args.console)?;
        return Ok(UNKNOWN_CONSOLE);
    };
    let body = read(&format!("/api/consoles?id={}", found.id))?;
    if args.format == Format::Json {
        writeln!(out, "{body}")?;
        return Ok(0);
    }
    let console = parse(body)?
        .consoles
        .pop()
        .context("the daemon gave no console")?;
    if rows {
        write!(out, "{}", format::rows_table(&console.rows))?;
    } else {
        write!(out, "{}", format::detail(&console))?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn listed() -> serde_json::Value {
        json!({ "mode": "job", "consoles": [{
            "id": 12, "repo": "owner/repo", "agent": "claude", "name": "fincal #1",
            "processes": { "mode": "job", "count": 3, "complete": true,
                "per_process": true, "memory": 10_485_760, "commit": null,
                "cpu_ms": null, "work": 1, "last_activity": null, "read_at": 1 },
        }]})
    }

    #[test]
    fn the_console_list_table_shows_memory_in_mb() {
        let mut out = Vec::new();
        let args = ListArgs {
            format: Format::Text,
        };
        list(&|_| Ok(listed()), args.format, &mut out).expect("the list prints");
        let text = String::from_utf8(out).expect("text");
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next().expect("a header").split_whitespace().collect();
        assert_eq!(head, ["ID", "NAME", "AGENT", "MODE", "PROCESSES", "MEMORY"]);
        let row: Vec<&str> = lines.next().expect("a row").split_whitespace().collect();
        assert_eq!(
            row,
            ["12", "fincal", "#1", "claude", "job", "3", "10", "MB"]
        );
    }

    #[test]
    fn an_unknown_console_exits_two() {
        let args = ConsoleArgs {
            console: "nope".to_owned(),
            format: Format::Text,
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let cmd = ConsoleCommand::Show(args);
        let code = execute(&|_| Ok(listed()), &cmd, &mut out, &mut err).expect("it runs");
        assert_eq!(code, 2);
        assert_eq!(out, Vec::<u8>::new());
        assert_eq!(String::from_utf8(err).expect("text").lines().count(), 1);
    }
}
