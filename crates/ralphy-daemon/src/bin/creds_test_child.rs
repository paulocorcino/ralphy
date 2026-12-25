//! Test helper child: it stands in for `systemd-creds` in the tests of the store key.
//!
//! The words that start with `--fake-` come first, and the rest is what `systemd-creds` is
//! asked: `--user --name=<name> encrypt|decrypt - -`, or `has-tpm2`.
//! - `--fake-record=<file>` adds the arguments and the variables of its environment to the file.
//! - `--fake-hang` sleeps and never reads its input.
//! - `--fake-fail=<text>` writes the text on stderr and ends with an error.
//! - `--fake-tpm=yes` says that a TPM works; with no word it says `no`.
//!
//! A credential is the name and the bytes with each byte changed, so it opens only with the
//! same name.

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};

const MAGIC: &[u8] = b"FAKE-CREDENTIAL\0";
const MASK: u8 = 0x5a;

fn main() -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args
        .iter()
        .take_while(|arg| arg.starts_with("--fake-"))
        .count();
    let (modes, real) = args.split_at(split);
    let mode = |name: &str| modes.iter().find_map(|word| word.strip_prefix(name));
    if let Some(file) = mode("--fake-record=") {
        record(Path::new(file), real)?;
    }
    if modes.iter().any(|word| word == "--fake-hang") {
        std::thread::sleep(Duration::from_secs(3600));
    }
    if let Some(text) = mode("--fake-fail=") {
        writeln!(std::io::stderr(), "{text}")?;
        return Ok(ExitCode::FAILURE);
    }
    match real {
        [verb] if verb == "has-tpm2" => tpm(mode("--fake-tpm=") == Some("yes")),
        [user, name, verb, from, to] if user == "--user" && from == "-" && to == "-" => {
            let name = name.strip_prefix("--name=").context("a name")?;
            credential(verb, name)
        }
        _ => bail!("the fake does not know {real:?}"),
    }
}

fn record(file: &Path, real: &[String]) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)?;
    for arg in real {
        writeln!(file, "arg: {arg}")?;
    }
    for (name, value) in std::env::vars_os() {
        writeln!(
            file,
            "env: {}={}",
            name.to_string_lossy(),
            value.to_string_lossy()
        )?;
    }
    Ok(())
}

fn tpm(works: bool) -> Result<ExitCode> {
    writeln!(std::io::stdout(), "{}", if works { "yes" } else { "no" })?;
    Ok(if works {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn credential(verb: &str, name: &str) -> Result<ExitCode> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    let output = match verb {
        "encrypt" => [MAGIC, name.as_bytes(), b"\0", &masked(&input)].concat(),
        "decrypt" => match open(&input, name) {
            Ok(plain) => plain,
            Err(reason) => {
                writeln!(std::io::stderr(), "{reason}")?;
                return Ok(ExitCode::FAILURE);
            }
        },
        _ => bail!("the fake does not know the verb {verb}"),
    };
    std::io::stdout().write_all(&output)?;
    Ok(ExitCode::SUCCESS)
}

fn masked(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|byte| byte ^ MASK).collect()
}

fn open(credential: &[u8], name: &str) -> Result<Vec<u8>, &'static str> {
    let rest = credential
        .strip_prefix(MAGIC)
        .ok_or("Bad credential format")?;
    let rest = rest
        .strip_prefix(name.as_bytes())
        .and_then(|rest| rest.strip_prefix(b"\0"))
        .ok_or("Name in credential doesn't match")?;
    Ok(masked(rest))
}
