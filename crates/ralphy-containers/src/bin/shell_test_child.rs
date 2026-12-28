//! A shell of a container for tests: it starts a job in its session that does not
//! hold its token, prints the PID of the job, and runs until it is ended.

use std::io::{self, Write as _};
use std::process::Command;
use std::time::Duration;

/// Longer than a test takes, so a test that failed leaves nothing for long.
const LIFE: Duration = Duration::from_secs(60);

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() != Some("job") {
        let mut job = Command::new(std::env::current_exe()?);
        let job = job.arg("job").env_remove("RALPHY_SHELL").spawn()?;
        writeln!(io::stdout(), "{}", job.id())?;
    }
    std::thread::sleep(LIFE);
    Ok(())
}
