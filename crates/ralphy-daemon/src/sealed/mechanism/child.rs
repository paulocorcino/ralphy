//! A short run of a system program that a mechanism asks (ADR-0072 D9).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

/// The room in the error for what the program says on stderr.
const REASON_CHARS: usize = 200;
/// Where a system program is, NixOS last. A folder of the `PATH` can be one that the user
/// writes, and a cron job has a short `PATH`.
const FOLDERS: [&str; 5] = [
    "/usr/bin",
    "/bin",
    "/usr/sbin",
    "/sbin",
    "/run/current-system/sw/bin",
];

/// The path of the system program `name`.
pub(super) fn system_program(name: &str) -> Result<PathBuf, String> {
    program_in(&FOLDERS.map(Path::new), name)
}

fn program_in(folders: &[&Path], name: &str) -> Result<PathBuf, String> {
    let mut paths = folders.iter().map(|folder| folder.join(name));
    paths
        .find(|path| path.is_file())
        .ok_or_else(|| format!("{name} is not on this system"))
}

/// What a program left. Its stdout is overwritten when it is dropped.
pub(super) struct Ended {
    program: String,
    status: ExitStatus,
    pub(super) stdout: Zeroizing<Vec<u8>>,
    stderr: Vec<u8>,
}

impl Ended {
    /// That it failed: its name, its exit code and the first line it said on stderr. `None` when
    /// it ended well.
    pub(super) fn failure(&self) -> Option<String> {
        let (program, status) = (&self.program, self.status);
        if status.success() {
            return None;
        }
        Some(match words_of(&self.stderr) {
            words if words.is_empty() => format!("{program} failed: {status}"),
            words => format!("{program} failed: {status}: {words}"),
        })
    }
}

/// Why a program has no end to look at.
#[derive(Debug, thiserror::Error)]
pub(super) enum NotEnded {
    #[error("{0}")]
    NotStarted(String),
    /// It was stopped, or its output was lost.
    #[error("{0}")]
    Stopped(String),
}

/// What `command` wrote on its stdout, as [`ended`] gives it. It is an error when the program
/// does not end well.
pub(super) fn run(
    command: Command,
    input: Option<&[u8]>,
    limit: Duration,
    cap: u64,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let ended = ended(command, input, limit, cap).map_err(|e| e.to_string())?;
    ended.failure().map_or(Ok(ended.stdout), Err)
}

/// Runs `command` to its end, with `input` on its stdin when there is one. It is an error when
/// the program does not end inside `limit`, or writes more than `cap` bytes; it is then stopped.
pub(super) fn ended(
    mut command: Command,
    input: Option<&[u8]>,
    limit: Duration,
    cap: u64,
) -> Result<Ended, NotEnded> {
    let until = Instant::now() + limit;
    let program = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(input.map_or_else(Stdio::null, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    ralphy_proc_util::no_window(&mut command);
    ralphy_proc_util::own_process_group(&mut command);
    crate::child_env::remove_secrets(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| NotEnded::NotStarted(format!("starting {program}: {e}")))?;
    if let Some(input) = input {
        feed(&mut child, input);
    }
    let Output {
        status,
        stdout,
        stderr,
    } = ralphy_proc_util::output_within(child, Some(until), cap)
        .map_err(|e| NotEnded::Stopped(format!("{program} {e}")))?;
    Ok(Ended {
        program,
        status,
        stdout: Zeroizing::new(stdout),
        stderr,
    })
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
        let said = run(list(), None, minute, u64::MAX).unwrap();
        assert!(said.len() > 100);
        let late = run(list(), None, Duration::ZERO, u64::MAX).unwrap_err();
        assert!(late.ends_with("did not end in time"), "{late}");
        let long = run(list(), None, minute, 100).unwrap_err();
        assert!(long.ends_with("wrote too much"), "{long}");
        let mut refused = list();
        refused.arg("--no-such-option");
        let failed = run(refused, None, minute, u64::MAX).unwrap_err();
        assert!(failed.contains(" failed: "), "{failed}");
    }

    #[test]
    fn a_system_program_is_found_in_the_system_folders_only() {
        let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // A folder with the name of the program is not the program.
        std::fs::create_dir(first.path().join("cargo")).unwrap();
        let program = second.path().join("cargo");
        std::fs::write(&program, "").unwrap();
        let folders = [first.path(), second.path()];
        assert_eq!(program_in(&folders, "cargo"), Ok(program));
        // Cargo is on the `PATH` of a test.
        assert_eq!(
            program_in(&folders[..1], "cargo"),
            Err("cargo is not on this system".to_owned())
        );
    }
}
