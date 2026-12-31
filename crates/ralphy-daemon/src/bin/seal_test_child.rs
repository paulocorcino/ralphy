//! Test helper child: it stands in for the Ralphy binary for Windows, asked from WSL.
//!
//! It writes the protocol by hand, so a change of one side alone fails. The file `fake-mode` in
//! its working folder, which must be its own folder, changes what it does:
//! - `hang` sleeps and never reads its input.
//! - `old` does not know the command, as a version of Ralphy from before it.
//! - `refuse <words>` refuses with these words.
//! - `fail` answers, then fails.
//! - `only <socket>` answers when `WSL_INTEROP` ends with this name; else it fails as WSL does.
//!
//! It adds a line to `fake-asked` each time it starts.
//!
//! What it protects is a name, then the bytes with each byte changed.

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};

const PROTECT: &[u8] = b"RALPHY-SEAL 1 protect\n";
const OPEN: &[u8] = b"RALPHY-SEAL 1 open\n";
const MADE_HERE: &[u8] = b"by the Windows account:";

fn main() -> Result<ExitCode> {
    let own = std::env::current_exe()?;
    let here = std::fs::canonicalize(std::env::current_dir()?)?;
    let own = std::fs::canonicalize(own.parent().context("a folder")?)?;
    ensure!(here == own, "started in {}", here.display());
    let args: Vec<String> = std::env::args().skip(1).collect();
    ensure!(args == ["seal-bytes"], "asked {args:?}");
    note_the_question()?;
    let mode = std::fs::read_to_string("fake-mode").unwrap_or_default();
    match mode.split_once(' ') {
        Some(("refuse", words)) => refuse(words),
        Some(("only", socket)) if came_through(socket) => answer(),
        Some(("only", _)) => {
            writeln!(std::io::stderr(), "<3>WSL ERROR: accept4 failed 110")?;
            Ok(ExitCode::FAILURE)
        }
        _ if mode == "hang" => {
            std::thread::sleep(Duration::from_secs(3600));
            Ok(ExitCode::FAILURE)
        }
        _ if mode == "old" => {
            writeln!(std::io::stderr(), "error: unrecognized subcommand")?;
            Ok(ExitCode::from(2))
        }
        _ if mode == "fail" => answer().map(|_| ExitCode::FAILURE),
        _ => answer(),
    }
}

fn note_the_question() -> Result<()> {
    let mut asked = std::fs::File::options();
    let mut asked = asked.append(true).create(true).open("fake-asked")?;
    Ok(writeln!(asked, "asked")?)
}

fn came_through(socket: &str) -> bool {
    std::env::var_os("WSL_INTEROP").is_some_and(|used| Path::new(&used).ends_with(socket))
}

fn refuse(words: &str) -> Result<ExitCode> {
    writeln!(std::io::stdout(), "RALPHY-SEAL 1 refused {words}")?;
    Ok(ExitCode::FAILURE)
}

fn answer() -> Result<ExitCode> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    let masked = |bytes: &[u8]| bytes.iter().map(|byte| byte ^ 0x5a).collect::<Vec<u8>>();
    let output = if let Some(plain) = input.strip_prefix(PROTECT) {
        ensure!(!is_in_the_environment(plain), "the bytes are in a variable");
        [MADE_HERE, &masked(plain)].concat()
    } else if let Some(protected) = input.strip_prefix(OPEN) {
        match protected.strip_prefix(MADE_HERE) {
            Some(bytes) => masked(bytes),
            None => return refuse("damaged"),
        }
    } else {
        bail!("the fake does not know this question");
    };
    let mut stdout = std::io::stdout();
    stdout.write_all(b"RALPHY-SEAL 1 ok\n")?;
    stdout.write_all(&output)?;
    stdout.flush()?;
    Ok(ExitCode::SUCCESS)
}

fn is_in_the_environment(bytes: &[u8]) -> bool {
    std::env::vars_os().any(|(_, value)| {
        let value = value.as_encoded_bytes();
        value.windows(bytes.len().max(1)).any(|part| part == bytes)
    })
}
