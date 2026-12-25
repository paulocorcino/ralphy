//! A short run of a system program that a mechanism asks (ADR-0072 D9).

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

/// What `command` wrote on its stdout. It is an error when the program does not end well inside
/// `limit`, or writes more than `cap` bytes; it is then stopped.
pub(super) fn output_of(
    mut command: Command,
    limit: Duration,
    cap: u64,
) -> Result<Vec<u8>, String> {
    let until = Instant::now() + limit;
    let program = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    ralphy_proc_util::no_window(&mut command);
    crate::child_env::remove_secrets(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("starting {program}: {e}"))?;
    let said = read_until(&mut child, until, cap);
    let ended = said.and_then(|said| Ok((said, end_until(&mut child, until)?)));
    match ended {
        Ok((said, status)) if status.success() => Ok(said),
        Ok((_, status)) => Err(format!("{program} failed: {status}")),
        Err(e) => {
            ralphy_proc_util::kill_tree(&mut child);
            Err(format!("{program} {e}"))
        }
    }
}

const TOO_SLOW: &str = "did not end in time";

fn read_until(child: &mut Child, until: Instant, cap: u64) -> Result<Vec<u8>, String> {
    let stdout = child.stdout.take().ok_or("has no output to read")?;
    let (sender, said) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let read = stdout.take(cap.saturating_add(1)).read_to_end(&mut text);
        if sender.send(read.map(|_| text)).is_err() {
            tracing::debug!("the output of a program came after its limit");
        }
    });
    let text = said
        .recv_timeout(until.saturating_duration_since(Instant::now()))
        .map_err(|e| match e {
            RecvTimeoutError::Timeout => TOO_SLOW,
            RecvTimeoutError::Disconnected => "gave no output",
        })?
        .map_err(|e| format!("gave no output: {e}"))?;
    if u64::try_from(text.len()).is_ok_and(|len| len <= cap) {
        Ok(text)
    } else {
        Err("wrote too much".to_owned())
    }
}

fn end_until(child: &mut Child, until: Instant) -> Result<ExitStatus, String> {
    loop {
        let ended = child.try_wait().map_err(|e| format!("did not end: {e}"))?;
        if let Some(status) = ended {
            return Ok(status);
        }
        if Instant::now() >= until {
            return Err(TOO_SLOW.to_owned());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list of the tests of this binary: more than 100 bytes, in a moment.
    fn list() -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.arg("--list");
        command
    }

    #[test]
    fn a_system_program_has_a_time_limit_and_an_output_cap() {
        let minute = Duration::from_secs(60);
        let said = output_of(list(), minute, u64::MAX).unwrap();
        assert!(said.len() > 100);
        let late = output_of(list(), Duration::ZERO, u64::MAX).unwrap_err();
        assert!(late.ends_with("did not end in time"), "{late}");
        let long = output_of(list(), minute, 100).unwrap_err();
        assert!(long.ends_with("wrote too much"), "{long}");
        let mut refused = list();
        refused.arg("--no-such-option");
        let failed = output_of(refused, minute, u64::MAX).unwrap_err();
        assert!(failed.contains(" failed: "), "{failed}");
    }
}
