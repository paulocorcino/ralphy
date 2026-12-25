//! A short run of a system program that a mechanism asks (ADR-0072 D9).

use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

/// What the program says on stderr that is read, and its room in the error.
const REASON_CAP: u64 = 512;
const REASON_CHARS: usize = 200;
/// The room that the output has before it grows: a key and its blob are smaller.
const FIRST_READ: u64 = 8192;

/// What `command` wrote on its stdout. It is an error when the program does not end well inside
/// `limit`, or writes more than `cap` bytes; it is then stopped.
pub(super) fn output_of(command: Command, limit: Duration, cap: u64) -> Result<Vec<u8>, String> {
    run(command, None, limit, cap).map(|mut said| std::mem::take(&mut *said))
}

/// [`output_of`], with `input` on the stdin of the program when there is one. A program that
/// never reads it is stopped at the limit too. The output is overwritten when it is dropped.
pub(super) fn run(
    mut command: Command,
    input: Option<&[u8]>,
    limit: Duration,
    cap: u64,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let until = Instant::now() + limit;
    let program = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(input.map_or_else(Stdio::null, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    ralphy_proc_util::no_window(&mut command);
    crate::child_env::remove_secrets(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("starting {program}: {e}"))?;
    let reason = read_reason(&mut child);
    if let Some(input) = input {
        feed(&mut child, input);
    }
    let said = read_until(&mut child, until, cap);
    let ended = said.and_then(|said| Ok((said, end_until(&mut child, until)?)));
    match ended {
        Ok((said, status)) if status.success() => Ok(said),
        Ok((_, status)) => Err(failed(&program, status, &reason)),
        Err(e) => {
            ralphy_proc_util::kill_tree(&mut child);
            Err(format!("{program} {e}"))
        }
    }
}

fn failed(program: &str, status: ExitStatus, reason: &Receiver<Vec<u8>>) -> String {
    let said = reason
        .recv_timeout(Duration::from_millis(200))
        .unwrap_or_default();
    match words_of(&said) {
        words if words.is_empty() => format!("{program} failed: {status}"),
        words => format!("{program} failed: {status}: {words}"),
    }
}

/// The first line of what a program said on stderr, as text with no control character.
pub(super) fn words_of(said: &[u8]) -> String {
    let text = String::from_utf8_lossy(said);
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let clean = line.chars().filter(|c| !c.is_control());
    clean
        .take(REASON_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Writes `input` from its own thread, so a program that never reads it does not hold the caller.
fn feed(child: &mut Child, input: &[u8]) {
    let Some(mut stdin) = child.stdin.take() else {
        return;
    };
    let input = Zeroizing::new(input.to_vec());
    std::thread::spawn(move || {
        if let Err(e) = stdin.write_all(&input) {
            tracing::debug!("a program did not read its input: {e}");
        }
    });
}

/// The start of stderr, sent once it is read. The rest is read and dropped, so the program never
/// waits on a full pipe.
fn read_reason(child: &mut Child) -> Receiver<Vec<u8>> {
    let (sender, said) = mpsc::channel();
    let Some(mut stderr) = child.stderr.take() else {
        return said;
    };
    std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Err(e) = (&mut stderr).take(REASON_CAP).read_to_end(&mut text) {
            tracing::debug!("the stderr of a program was not read: {e}");
        }
        if sender.send(text).is_err() {
            tracing::debug!("the stderr of a program came after it was needed");
        }
        if let Err(e) = std::io::copy(&mut stderr, &mut std::io::sink()) {
            tracing::debug!("the stderr of a program was not drained: {e}");
        }
    });
    said
}

const TOO_SLOW: &str = "did not end in time";

fn read_until(child: &mut Child, until: Instant, cap: u64) -> Result<Zeroizing<Vec<u8>>, String> {
    let stdout = child.stdout.take().ok_or("has no output to read")?;
    let (sender, said) = mpsc::channel();
    std::thread::spawn(move || {
        let room = usize::try_from(cap.saturating_add(1).min(FIRST_READ)).unwrap_or(0);
        let mut text = Zeroizing::new(Vec::with_capacity(room));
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
