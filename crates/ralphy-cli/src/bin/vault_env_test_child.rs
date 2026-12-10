//! Test-only helper child for `tests/verbs/vault_cli.rs`: the command `ralphy vault run`
//! starts, so a test reads what the command got and what its output became.
//!
//! - `env`: prints each argument and each variable of its environment, on stdout and stderr.
//! - `split <NAME>`: writes the value of `NAME` in two halves, with a flush and a pause between.
//! - `exit <code>`: exits with `code`.
//! - `touch <file>`: creates `file`, so a test can see that the command ran.
//! - `grandchild <file>`: starts `hold <file>` with its own output, writes a line and exits.
//! - `hold <file>`: waits until `file` or its folder is there no more, at most 60 seconds.
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

fn main() -> std::io::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["split", name] => split(name)?,
        ["exit", code] => return Ok(ExitCode::from(code.parse::<u8>().unwrap_or(1))),
        ["touch", file] => std::fs::write(file, "ran")?,
        ["grandchild", file] => grandchild(file)?,
        ["hold", file] => hold(Path::new(file)),
        _ => print_env(&args)?,
    }
    Ok(ExitCode::SUCCESS)
}

/// Each argument and each variable as `NAME=value`, on stdout and on stderr.
fn print_env(args: &[String]) -> std::io::Result<()> {
    let mut lines: Vec<String> = args.iter().map(|arg| format!("arg={arg}")).collect();
    for (name, value) in std::env::vars_os() {
        lines.push(format!(
            "{}={}",
            name.to_string_lossy(),
            value.to_string_lossy()
        ));
    }
    let text = lines.join("\n") + "\n";
    std::io::stdout().lock().write_all(text.as_bytes())?;
    std::io::stderr().lock().write_all(text.as_bytes())
}

fn split(name: &str) -> std::io::Result<()> {
    let value = std::env::var(name).unwrap_or_default();
    let (first, second) = value.as_bytes().split_at(value.len() / 2);
    let mut out = std::io::stdout().lock();
    out.write_all(first)?;
    out.flush()?;
    std::thread::sleep(Duration::from_millis(300));
    out.write_all(second)?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Leaves a process that holds this command's output open, as a server started in the
/// background does.
fn grandchild(file: &str) -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .args(["hold", file])
        .spawn()?;
    let mut out = std::io::stdout().lock();
    out.write_all(b"the command is done\n")?;
    out.flush()
}

fn hold(file: &Path) {
    let until = Instant::now() + Duration::from_secs(60);
    let held = || !file.exists() && file.parent().is_some_and(Path::exists);
    while held() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
}
