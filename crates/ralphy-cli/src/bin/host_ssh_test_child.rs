//! Test helper child of `tests/verbs/host_peer_key.rs` and `host_replace_key.rs`: it
//! stands in for the `ssh` that `ralphy host` runs. It asks its askpass program for the passphrase
//! of the key file in its argv, and adds the last argument, that file and the
//! answer to `ssh.log` beside itself. Then it prints the text that
//! `answers.json` beside it gives for the command: pairs of a needle and a
//! text, where the first needle in the command wins. A tunnel (`-N`) ends. With a file
//! `another-key` beside itself it asks nothing, as when `ssh` signs in with another key.
//! `args.log` gets each argv. An `ssh` that only offers a public key adds that key to
//! `offered.log`, and its own log is the text of `offer.txt`.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};

fn main() -> Result<()> {
    let exe = std::env::current_exe()?;
    let folder = exe.parent().context("a folder")?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.last().context("no command")?;
    let is_tunnel = args.iter().any(|arg| arg == "-N");
    let key = args.iter().skip_while(|arg| *arg != "-i").nth(1);

    add_line(folder, "args.log", &args.join(" "))?;
    if command == "exit" {
        let key = key.context("no public key")?;
        add_line(folder, "offered.log", std::fs::read_to_string(key)?.trim())?;
        let log = std::fs::read_to_string(folder.join("offer.txt"))?;
        write!(std::io::stderr(), "{log}")?;
        return Ok(());
    }
    let key_asks = key.filter(|_| !folder.join("another-key").exists());

    let what = if is_tunnel { "tunnel" } else { "command" };
    let answer = key_asks.map_or_else(|| Ok(String::new()), |key| ask(key))?;
    let key = key.map_or("no key file", String::as_str);
    add_line(folder, "ssh.log", &format!("{what} {key} {answer}"))?;
    if is_tunnel {
        bail!("the tunnel closed");
    }

    let answers = std::fs::read_to_string(folder.join("answers.json"))?;
    let answers: Vec<(String, String)> = serde_json::from_str(&answers)?;
    let found = answers.iter().find(|(needle, _)| command.contains(needle));
    let (_, text) = found.with_context(|| format!("no answer for {command}"))?;
    write!(std::io::stdout(), "{text}")?;
    Ok(())
}

fn add_line(folder: &Path, log: &str, line: &str) -> Result<()> {
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(log))?;
    writeln!(log, "{line}")?;
    Ok(())
}

/// What the askpass program answers; empty when it fails, as OpenSSH reads it,
/// or when this `ssh` has none.
fn ask(key: &str) -> Result<String> {
    let Some(askpass) = std::env::var_os("SSH_ASKPASS") else {
        return Ok(String::new());
    };
    let out = Command::new(askpass)
        .arg(format!("Enter passphrase for key '{key}': "))
        .stdin(Stdio::null())
        .output()?;
    let answer = if out.status.success() {
        out.stdout
    } else {
        Vec::new()
    };
    Ok(String::from_utf8(answer)?.trim_end().to_owned())
}
