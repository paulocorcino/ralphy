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
//! - `sleep`: live for 60 s; the first Ctrl+C does not end it.

#![expect(
    clippy::print_stdout,
    reason = "a test helper child: the parent test reads what it prints"
)]

use std::io::Write as _;
use std::time::{Duration, Instant};

const LIFETIME: Duration = Duration::from_secs(60);

fn main() -> std::io::Result<()> {
    ralphy_proc_util::stop_signal::install()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode] if mode == "sleep" => {
            std::thread::sleep(LIFETIME);
            Ok(())
        }
        [mode, file] if mode == "procs" => {
            println!("procs={}", std::fs::read_to_string(file)?.trim());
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
        .stdout(std::process::Stdio::null())
        .spawn()?;
    let console = std::env::var("RALPHY_CONSOLE_ID").unwrap_or_default();
    println!("pid={}", std::process::id());
    println!("pid={}", grandchild.id());
    println!("console={console}");
    println!("ready");
    std::io::stdout().flush()?;
    let start = Instant::now();
    let mut told = false;
    while start.elapsed() < LIFETIME {
        if !told && ralphy_proc_util::stop_signal::received() {
            println!("got ctrl-c");
            std::io::stdout().flush()?;
            told = true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    grandchild.wait().map(drop)
}
