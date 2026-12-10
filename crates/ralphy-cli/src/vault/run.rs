//! `ralphy vault run`: the command with the fields of vault secrets in its environment, and
//! each hidden value replaced by `***` in its stdout and stderr (ADR-0092 D11, D14).

use std::io::{Read, Write};
use std::process::{Command, ExitCode, Stdio};

use anyhow::{anyhow, Context, Result};
use clap::Args;
use serde::Deserialize;
use serde_json::json;

use super::client::Daemon;

/// What replaces a hidden value in the output of the command.
const MASK: &[u8] = b"***";

/// The size of one read of the command's output.
const CHUNK: usize = 8192;

#[derive(Args)]
pub(crate) struct RunArgs {
    /// A vault secret whose fields the command gets as variables. Repeat it for more secrets;
    /// at least one is required.
    #[arg(long = "secret", value_name = "NAME", required = true)]
    secrets: Vec<String>,
    /// The command and its arguments, after `--`.
    #[arg(last = true, required = true, value_name = "COMMAND")]
    command: Vec<String>,
}

/// One variable of the `vault.env` reply.
#[derive(Deserialize)]
struct Variable {
    name: String,
    value: Option<String>,
    hidden: bool,
}

pub(super) fn run(daemon: &Daemon, args: &RunArgs) -> Result<ExitCode> {
    let (program, program_args) = args
        .command
        .split_first()
        .context("a command to run is required after `--`")?;
    let payload = json!({ "secrets": args.secrets, "program": program, "args": program_args });
    let reply = daemon.ask("vault.env", payload)?;
    let variables: Vec<Variable> = serde_json::from_value(super::at(&reply, "env").clone())
        .context("reading the variables of the daemon's reply")?;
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
    let out = pump_in_thread(stdout, std::io::stdout(), Mask::new(&hidden));
    let err = pump_in_thread(stderr, std::io::stderr(), Mask::new(&hidden));
    let status = child
        .wait()
        .with_context(|| format!("waiting for {program}"))?;
    for pump in [out, err] {
        pump.join()
            .map_err(|_panic| anyhow!("the copy of the command's output stopped"))?
            .context("copying the command's output")?;
    }
    Ok(exit_code(status.code()))
}

/// A variable already in this environment is replaced; the warning names it, never a value.
fn warn_replaced(variables: &[Variable]) {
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
fn exit_code(code: Option<i32>) -> ExitCode {
    code.and_then(|c| u8::try_from(c).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from)
}

fn pump_in_thread<R, W>(from: R, to: W, mask: Mask) -> std::thread::JoinHandle<std::io::Result<()>>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    std::thread::spawn(move || pump(from, to, mask))
}

/// Copies `from` to `to` through `mask`, flushing after each read so a prompt shows.
fn pump(mut from: impl Read, mut to: impl Write, mut mask: Mask) -> std::io::Result<()> {
    let mut buf = vec![0; CHUNK];
    loop {
        let read = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        to.write_all(&mask.push(buf.get(..read).unwrap_or_default()))?;
        to.flush()?;
    }
    to.write_all(&mask.finish())?;
    to.flush()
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
