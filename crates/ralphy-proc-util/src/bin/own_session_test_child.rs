//! Test helper child of `tests/own_session.rs`. With no argument it starts
//! itself with `hold` in a new session, prints the pid of that child, and waits
//! for it. With `hold` it prints `leader` when it leads its session, and stays.

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use ralphy_proc_util::session;

fn main() -> ExitCode {
    let done = if std::env::args().nth(1).as_deref() == Some("hold") {
        hold()
    } else {
        wait_for_a_child()
    };
    done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS)
}

fn wait_for_a_child() -> std::io::Result<()> {
    session::end_sessions_on_stop()?;
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("hold");
    let (mut child, _session) = session::spawn_in_own_session(&mut cmd)?;
    writeln!(std::io::stdout(), "{}", child.id())?;
    child.wait().map(drop)
}

fn hold() -> std::io::Result<()> {
    if leads_its_session() {
        writeln!(std::io::stdout(), "leader")?;
    }
    std::thread::sleep(Duration::from_secs(60));
    Ok(())
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "FFI: getsid of this process")]
fn leads_its_session() -> bool {
    // SAFETY: both calls take plain integers and touch no memory.
    unsafe { libc::getsid(0) == libc::getpid() }
}

#[cfg(not(unix))]
fn leads_its_session() -> bool {
    false
}
