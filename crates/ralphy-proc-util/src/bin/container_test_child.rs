//! Test helper child for `container`: it prints `pid=<own pid>`, waits for one
//! line on stdin, starts N grandchildren (the first argument), prints
//! `pid=<pid>` for each, then `ready`, and exits when stdin closes.
//!
//! With `--leave-job` it also starts one grandchild with
//! `CREATE_BREAKAWAY_FROM_JOB` (Windows) and prints `left=<pid>` for it.
//! A grandchild is this binary with the argument `sleep`: it sleeps 60 seconds,
//! so a grandchild that no job ends still goes away by itself.

use std::io::{BufRead, Write};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("sleep") {
        std::thread::sleep(Duration::from_secs(60));
        return ExitCode::SUCCESS;
    }
    let count: usize = args.first().and_then(|n| n.parse().ok()).unwrap_or(0);
    let leave = args.iter().any(|a| a == "--leave-job");
    match run(count, leave) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("error={e}"));
            ExitCode::FAILURE
        }
    }
}

fn run(count: usize, leave: bool) -> std::io::Result<()> {
    say(&format!("pid={}", std::process::id()));
    let stdin = std::io::stdin();
    let mut line = String::new();
    stdin.lock().read_line(&mut line)?;
    for _ in 0..count {
        let child = grandchild(false).spawn()?;
        say(&format!("pid={}", child.id()));
    }
    if leave {
        let child = grandchild(true).spawn()?;
        say(&format!("left={}", child.id()));
    }
    say("ready");
    while stdin.lock().read_line(&mut line)? > 0 {}
    Ok(())
}

fn grandchild(leave: bool) -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap_or_default());
    cmd.arg("sleep")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    breakaway(&mut cmd, leave);
    cmd
}

#[cfg(windows)]
fn breakaway(cmd: &mut Command, leave: bool) {
    use std::os::windows::process::CommandExt;
    if leave {
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB);
    }
}

#[cfg(not(windows))]
fn breakaway(_cmd: &mut Command, _leave: bool) {}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        // The test that reads this line has gone; nothing is left to tell.
    }
}
