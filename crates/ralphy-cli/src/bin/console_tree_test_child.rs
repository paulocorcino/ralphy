//! Test helper child for `tests/console_container.rs`: it stands in for an
//! agent that a console starts through the console launcher.
//!
//! Behavior:
//! - No argument: start a copy of itself in `sleep` mode (the grandchild),
//!   print `pid=<own pid>`, `pid=<grandchild pid>`, `console=<RALPHY_CONSOLE_ID>`
//!   and `ready`, then live for 60 s. The first Ctrl+C prints `got ctrl-c` and
//!   the child keeps running.
//! - `mark <file>`: write the own pid to `<file>` first, then as above.
//! - `procs <file>`: print `procs=<text of file>` and exit 0.
//! - `sleep`: print `up` once its Ctrl+C handler is in place, then live for
//!   60 s; the first Ctrl+C does not end it. The agent prints `ready` only
//!   after this `up`, so a Ctrl+C sent at `ready` finds the handler.

use std::io::{BufRead as _, Write as _};
use std::time::{Duration, Instant};

const LIFETIME: Duration = Duration::from_secs(60);

fn main() -> std::io::Result<()> {
    ralphy_proc_util::stop_signal::install()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode] if mode == "sleep" => {
            writeln!(std::io::stdout(), "up")?;
            std::io::stdout().flush()?;
            std::thread::sleep(LIFETIME);
            Ok(())
        }
        [mode, file] if mode == "procs" => {
            writeln!(
                std::io::stdout(),
                "procs={}",
                std::fs::read_to_string(file)?.trim()
            )?;
            Ok(())
        }
        [mode, file] if mode == "mark" => {
            std::fs::write(file, std::process::id().to_string())?;
            agent()
        }
        _ => agent(),
    }
}

fn agent() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut grandchild = std::process::Command::new(exe)
        .arg("sleep")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    if let Some(out) = grandchild.stdout.take() {
        std::io::BufReader::new(out).read_line(&mut String::new())?;
    }
    let console = std::env::var("RALPHY_CONSOLE_ID").unwrap_or_default();
    writeln!(std::io::stdout(), "pid={}", std::process::id())?;
    writeln!(std::io::stdout(), "pid={}", grandchild.id())?;
    writeln!(std::io::stdout(), "console={console}")?;
    writeln!(std::io::stdout(), "ready")?;
    std::io::stdout().flush()?;
    let start = Instant::now();
    let mut told = false;
    while start.elapsed() < LIFETIME {
        if !told && ralphy_proc_util::stop_signal::received() {
            writeln!(std::io::stdout(), "got ctrl-c")?;
            std::io::stdout().flush()?;
            told = true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    grandchild.wait().map(drop)
}
