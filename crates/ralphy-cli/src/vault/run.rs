//! `ralphy vault run`: the command with the fields of vault secrets in its environment, and
//! each hidden value replaced by `***` in its stdout and stderr (ADR-0092 D11, D14).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use clap::Args;
use serde::Deserialize;
use serde_json::json;

use super::client::Daemon;

/// What replaces a hidden value in the output of the command.
const MASK: &[u8] = b"***";

/// The size of one read of the command's output.
const CHUNK: usize = 8192;

/// How long the output stays quiet after the command exits before `run` stops reading it: a
/// process the command started can hold the output open after the command ends.
const QUIET_AFTER_EXIT: Duration = Duration::from_millis(500);

/// How often `run` looks at the output while it waits for the end of it.
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// The flags of `run` and `shell` that choose the vault and its secrets.
#[derive(Args)]
pub(crate) struct ChoiceArgs {
    /// The vault profile whose secrets are given. With no --profile and no --secret, the
    /// secrets of the profile `dev` are given.
    #[arg(long, value_name = "NAME")]
    profile: Option<String>,
    /// A vault secret whose fields are given as variables, with the secrets of --profile when
    /// it is given. Repeat it for more secrets.
    #[arg(long = "secret", value_name = "NAME")]
    secrets: Vec<String>,
    /// Use the vault of the registered project that holds this folder.
    #[arg(long = "in", value_name = "FOLDER")]
    pub(super) in_folder: Option<PathBuf>,
}

impl ChoiceArgs {
    /// The payload of `vault.env`: the secrets asked for, and `rest`.
    pub(super) fn payload(&self, rest: serde_json::Value) -> serde_json::Value {
        let mut payload = json!({ "profile": self.profile, "secrets": self.secrets });
        if let (Some(fields), serde_json::Value::Object(rest)) = (payload.as_object_mut(), rest) {
            fields.extend(rest);
        }
        payload
    }
}

#[derive(Args)]
pub(crate) struct RunArgs {
    #[command(flatten)]
    pub(super) choice: ChoiceArgs,
    /// Print each variable the command would get and its secret, never a value, and run
    /// nothing.
    #[arg(long)]
    dry_run: bool,
    /// The command and its arguments, after `--`.
    #[arg(
        last = true,
        required_unless_present = "dry_run",
        value_name = "COMMAND"
    )]
    command: Vec<String>,
}

/// One variable of the `vault.env` reply.
#[derive(Deserialize)]
pub(super) struct Variable {
    pub(super) name: String,
    pub(super) value: Option<String>,
    hidden: bool,
}

/// One variable of the `vault.env` reply to a dry run: its name and its secret.
#[derive(Deserialize)]
struct Source {
    name: String,
    secret: String,
}

pub(super) fn run(daemon: &Daemon, args: &RunArgs) -> Result<ExitCode> {
    if args.dry_run {
        return dry_run(daemon, args);
    }
    let (program, program_args) = args
        .command
        .split_first()
        .context("a command to run is required after `--`")?;
    let payload = args
        .choice
        .payload(json!({ "program": program, "args": program_args }));
    let reply = daemon.ask("vault.env", payload)?;
    let variables: Vec<Variable> = serde_json::from_value(super::at(&reply, "env").clone())
        .context("reading the variables of the daemon's reply")?;
    if variables.is_empty() {
        eoutln!("warning: the vault gives this command no variable");
    }
    warn_replaced(&variables);
    let hidden: Vec<&str> = variables
        .iter()
        .filter(|v| v.hidden)
        .filter_map(|v| v.value.as_deref())
        .collect();
    let mut child = Command::new(program)
        .args(program_args)
        .envs(
            variables
                .iter()
                .filter_map(|v| Some((&v.name, v.value.as_ref()?))),
        )
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("starting {program}"))?;
    let stdout = child.stdout.take().context("the output of the command")?;
    let stderr = child.stderr.take().context("the errors of the command")?;
    let out = Pump::start(stdout, Box::new(std::io::stdout()), Mask::new(&hidden));
    let err = Pump::start(stderr, Box::new(std::io::stderr()), Mask::new(&hidden));
    let status = child
        .wait()
        .with_context(|| format!("waiting for {program}"))?;
    finish([out, err], QUIET_AFTER_EXIT)?;
    Ok(exit_code(status.code()))
}

/// Prints each variable a run would get, its secret, and whether it replaces a variable of
/// this environment. No value: the daemon sends none for a dry run.
fn dry_run(daemon: &Daemon, args: &RunArgs) -> Result<ExitCode> {
    let payload = args.choice.payload(json!({ "dry_run": true }));
    let reply = daemon.ask("vault.env", payload)?;
    let sources: Vec<Source> = serde_json::from_value(super::at(&reply, "env").clone())
        .context("reading the variables of the daemon's reply")?;
    if sources.is_empty() {
        outln!("The vault gives no variable.");
    }
    for source in &sources {
        let replaces = if std::env::var_os(&source.name).is_some() {
            "  (replaces the environment)"
        } else {
            ""
        };
        outln!("{}  from {}{replaces}", source.name, source.secret);
    }
    Ok(ExitCode::SUCCESS)
}

/// A variable already in this environment is replaced; the warning names it, never a value.
pub(super) fn warn_replaced(variables: &[Variable]) {
    for variable in variables {
        if std::env::var_os(&variable.name).is_some() {
            eoutln!(
                "warning: {} is already set; the command gets the value from the vault",
                variable.name
            );
        }
    }
}

/// The exit code of the command, or 1 when it has none that fits (a signal, or a Windows code
/// above 255).
pub(super) fn exit_code(code: Option<i32>) -> ExitCode {
    code.and_then(|c| u8::try_from(c).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from)
}

/// Waits for the end of each output of the command that exited, or until `quiet` passed with
/// nothing read: a process the command started may hold an output open for longer. A reader
/// still blocked then ends with this process.
fn finish(pumps: [Pump; 2], quiet: Duration) -> Result<()> {
    let exited = Instant::now();
    while !pumps.iter().all(Pump::is_done) {
        let last = pumps.iter().map(Pump::last_read).fold(exited, Instant::max);
        if last.elapsed() >= quiet {
            break;
        }
        std::thread::sleep(LOOK_EVERY);
    }
    for pump in pumps {
        pump.end()?;
    }
    Ok(())
}

/// One output of the command on its way to this terminal, read by its own thread.
struct Pump {
    sink: Arc<Mutex<Sink>>,
    thread: JoinHandle<std::io::Result<()>>,
}

impl Pump {
    fn start(from: impl Read + Send + 'static, to: Box<dyn Write + Send>, mask: Mask) -> Pump {
        let sink = Arc::new(Mutex::new(Sink {
            to,
            mask,
            last: Instant::now(),
            closed: false,
        }));
        let shared = Arc::clone(&sink);
        let thread = std::thread::spawn(move || pump(from, &shared));
        Pump { sink, thread }
    }

    fn is_done(&self) -> bool {
        self.thread.is_finished()
    }

    fn last_read(&self) -> Instant {
        lock(&self.sink).last
    }

    /// The end of the copy: the result of a reader that stopped, or the held bytes of one
    /// that still waits.
    fn end(self) -> Result<()> {
        if !self.thread.is_finished() {
            return lock(&self.sink)
                .close()
                .context("copying the command's output");
        }
        self.thread
            .join()
            .map_err(|_panic| anyhow!("the copy of the command's output stopped"))?
            .context("copying the command's output")
    }
}

/// Where the reader of one output writes, masked; shared with `run`, which closes it when it
/// stops waiting.
struct Sink {
    to: Box<dyn Write + Send>,
    mask: Mask,
    /// When the reader last read bytes.
    last: Instant,
    closed: bool,
}

impl Sink {
    fn write(&mut self, chunk: &[u8]) -> std::io::Result<()> {
        self.last = Instant::now();
        let masked = self.mask.push(chunk);
        self.to.write_all(&masked)?;
        self.to.flush()
    }

    /// Writes the held bytes; nothing is written after it.
    fn close(&mut self) -> std::io::Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let rest = self.mask.finish();
        self.to.write_all(&rest)?;
        self.to.flush()
    }
}

/// Each lock holds one write of the output: the sink stays whole after a panic.
fn lock(sink: &Mutex<Sink>) -> MutexGuard<'_, Sink> {
    sink.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Copies `from` to the sink through its mask, flushing after each read so a prompt shows.
fn pump(mut from: impl Read, sink: &Mutex<Sink>) -> std::io::Result<()> {
    let mut buf = vec![0; CHUNK];
    loop {
        let read = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let mut sink = lock(sink);
        if sink.closed {
            return Ok(());
        }
        sink.write(buf.get(..read).unwrap_or_default())?;
    }
    lock(sink).close()
}

/// Replaces the hidden values in a stream that comes in chunks. It holds back an end of the
/// output that could be the start of a value, so a value split across two chunks is still
/// replaced, and a prompt that is not the start of a value shows at once.
struct Mask {
    /// The values, longest first, so the longest match wins.
    values: Vec<Vec<u8>>,
    held: Vec<u8>,
}

impl Mask {
    fn new(values: &[&str]) -> Mask {
        let mut values: Vec<Vec<u8>> = values
            .iter()
            .filter(|v| !v.is_empty())
            .map(|v| v.as_bytes().to_vec())
            .collect();
        values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        values.dedup();
        Mask {
            values,
            held: Vec::new(),
        }
    }

    /// The bytes of `chunk` and of the held bytes that can be written now.
    fn push(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.held.extend_from_slice(chunk);
        self.drain(true)
    }

    /// Every held byte: the stream has ended.
    fn finish(&mut self) -> Vec<u8> {
        self.drain(false)
    }

    /// The masked held bytes. When `more_comes`, it stops at an end that a value starts with.
    fn drain(&mut self, more_comes: bool) -> Vec<u8> {
        let held = std::mem::take(&mut self.held);
        let mut out = Vec::with_capacity(held.len());
        let mut rest = held.as_slice();
        while let Some((&first, after)) = rest.split_first() {
            if let Some(value) = self.values.iter().find(|v| rest.starts_with(v)) {
                out.extend_from_slice(MASK);
                rest = rest.get(value.len()..).unwrap_or_default();
            } else if more_comes && self.values.iter().any(|v| v.starts_with(rest)) {
                break;
            } else {
                out.push(first);
                rest = after;
            }
        }
        self.held = rest.to_vec();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masked(values: &[&str], chunks: &[&str]) -> String {
        let mut mask = Mask::new(values);
        let mut out = Vec::new();
        for chunk in chunks {
            out.extend(mask.push(chunk.as_bytes()));
        }
        out.extend(mask.finish());
        String::from_utf8(out).expect("the output is text")
    }

    #[test]
    fn the_longest_value_wins_and_no_value_passes_everything() {
        assert_eq!(masked(&["ab", "abcd"], &["xabcdx"]), "x***x");
        assert_eq!(masked(&[], &["plain", " text"]), "plain text");
        assert_eq!(masked(&[""], &["plain"]), "plain");
    }

    #[test]
    fn only_an_end_that_starts_a_value_is_held_back() {
        let mut mask = Mask::new(&["secret"]);
        assert_eq!(mask.push(b"Password: "), b"Password: ");
        assert_eq!(mask.push(b"x sec"), b"x ");
        assert_eq!(mask.push(b"ret!"), b"***!");
        assert_eq!(mask.push(b"se"), b"");
        assert_eq!(mask.finish(), b"se");
    }

    #[test]
    fn a_value_split_after_its_first_byte_or_before_its_last_is_replaced() {
        let mut mask = Mask::new(&["XYZ123"]);
        assert_eq!(mask.push(b"key=X"), b"key=");
        assert_eq!(mask.push(b"YZ123\n"), b"***\n");
        assert_eq!(mask.push(b"key=XYZ12"), b"key=");
        assert_eq!(mask.push(b"3\n"), b"***\n");
        assert_eq!(mask.finish(), b"");
    }
}
