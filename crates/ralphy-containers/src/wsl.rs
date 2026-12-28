//! WSL containers (ADR-0105 D2, D4): the fixed arguments that reach the engine
//! in the session of this account, the start of a container, and the end of the
//! tunnels that a dead daemon left there.

use std::process::{Output, Stdio};
use std::time::Duration;

use ralphy_proc_util::{no_window, OutputError};
use tokio::io::{AsyncRead, AsyncReadExt as _};

use crate::error::of_io;
use crate::tunnel::ProgramFailed;
use crate::{EngineCause, EngineError, EngineText, SearchFailed, TunnelCommand, TunnelEnd};

/// The variable that marks the process of a tunnel in the session.
const MARKER: &str = "RALPHY_ENGINE_TUNNEL";
/// The first call of a session that is stopped takes seconds.
const SESSION_CALL: Duration = Duration::from_secs(20);
const SESSION_OUTPUT: u64 = 64 * 1024;

/// Prints the process ID and the marker of each tunnel in the session.
const LIST_TUNNELS: &str = r#"for p in /proc/[0-9]*; do
  marker=$(tr '\0' '\n' 2>/dev/null <"$p/environ" | sed -n 's/^RALPHY_ENGINE_TUNNEL=//p')
  [ -n "$marker" ] && echo "${p#/proc/} $marker"
done
true"#;

/// Which life of a daemon opened a tunnel: a daemon that starts takes a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelMarker(String);

impl TunnelMarker {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

/// The `wslc` program, for one life of a daemon.
#[derive(Debug, Clone)]
pub struct WslContainers {
    program: TunnelCommand,
    marker: TunnelMarker,
}

/// The old tunnels of the session were not ended.
#[derive(Debug, thiserror::Error)]
pub enum SweepFailed {
    #[error(transparent)]
    Search(#[from] SearchFailed),
    #[error("the program gave no output")]
    Output(#[from] OutputError),
    #[error("the program failed: {0}")]
    Ended(TunnelEnd),
}

impl WslContainers {
    /// `program` is `wslc` with no arguments; a test gives its fake some.
    pub fn new(program: TunnelCommand, marker: TunnelMarker) -> Self {
        Self { program, marker }
    }

    pub(crate) fn tunnel(&self) -> TunnelCommand {
        let marker = format!("{MARKER}={}", self.marker.0);
        self.in_session(["env", &marker, "docker", "system", "dial-stdio"])
    }

    /// The version of the program, which starts no session. `None` when it does not say it.
    pub(crate) async fn version(&self, limit: Duration) -> Option<String> {
        let asked = self.program.clone().and(["--version"]);
        match output_of(&asked, limit).await {
            Ok(output) => version_in(&String::from_utf8_lossy(&output.stdout)),
            Err(error) => {
                log::warn!("the version of WSL containers: the program {error}");
                None
            }
        }
    }

    /// A command that the session runs, in its virtual machine.
    fn in_session<'a>(&self, command: impl IntoIterator<Item = &'a str>) -> TunnelCommand {
        let run = ["system", "session", "run"];
        self.program.clone().and(run.into_iter().chain(command))
    }

    /// Ends each tunnel of the session with another marker, and says how many.
    pub(crate) async fn end_old_tunnels(self) -> Result<usize, SweepFailed> {
        let listed = self.list().await?;
        let old = old_tunnels(&listed, &self.marker);
        if old.is_empty() {
            return Ok(0);
        }
        let kill = self.in_session(["kill"].into_iter().chain(old.iter().copied()));
        if let Err(error) = run(&kill).await {
            // `kill` fails too when a process ended after the list was read.
            let now = self.list().await?;
            let left = old_tunnels(&now, &self.marker);
            if left.iter().any(|process| old.contains(process)) {
                return Err(error);
            }
        }
        Ok(old.len())
    }

    async fn list(&self) -> Result<String, SweepFailed> {
        run(&self.in_session(["sh", "-c", LIST_TUNNELS])).await
    }
}

/// The version in `printed`, such as `wslc 3.0.5.0`.
fn version_in(printed: &str) -> Option<String> {
    let is_version = |word: &&str| {
        word.starts_with(|first: char| first.is_ascii_digit())
            && word.contains('.')
            && word.len() <= 32
    };
    printed
        .split_whitespace()
        .find(is_version)
        .map(str::to_owned)
}

/// The process IDs in `listed` whose marker is not `current`.
fn old_tunnels<'a>(listed: &'a str, current: &TunnelMarker) -> Vec<&'a str> {
    let tunnels = listed
        .lines()
        .filter_map(|line| line.trim().split_once(' '));
    tunnels
        .filter(|(process, marker)| *marker != current.0 && process.parse::<u32>().is_ok())
        .map(|(process, _)| process)
        .collect()
}

/// Starts the container `id` with `program`, which is `wslc` with no arguments. A start
/// by the API of the engine leaves the service of Windows without the container: its
/// ports of Windows are closed and `wslc exec` refuses it (measured, `wslc` 3.0.5).
pub(crate) async fn start_container(
    program: &TunnelCommand,
    id: &str,
    limit: Duration,
) -> Result<(), EngineError> {
    if !is_whole_id(id) {
        return Err(EngineCause::Refused { status: 404 }.into());
    }
    ask(program.clone().and(["start", id]), limit).await
}

/// Removes the `network` with the ID `id`, or the `volume` with that name. The caller
/// checked `id`: it never starts with `-`.
pub(crate) async fn remove_object(
    program: &TunnelCommand,
    object: &str,
    id: &str,
    limit: Duration,
) -> Result<(), EngineError> {
    ask(program.clone().and([object, "remove", id]), limit).await
}

/// Runs `command`, which changes one thing and prints nothing that is read.
async fn ask(command: TunnelCommand, limit: Duration) -> Result<(), EngineError> {
    let output = match output_of(&command, limit).await {
        Ok(output) => output,
        Err(OutputError::TooSlow) => return Err(EngineCause::TimedOut.into()),
        Err(OutputError::Io(error)) => return Err(of_io(&error).into()),
        Err(error @ OutputError::TooMuch) => {
            log::warn!("a command of WSL containers {error}");
            return Err(EngineCause::NotReachable.into());
        }
    };
    let Some(end) = TunnelEnd::of(output.status, &output.stderr) else {
        return Ok(());
    };
    let text = EngineText::of(&String::from_utf8_lossy(&output.stderr));
    Err(EngineError::of_program(ProgramFailed { end, text }))
}

/// A name or a short ID can become that of another container.
fn is_whole_id(id: &str) -> bool {
    let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    id.len() == 64 && id.bytes().all(hex)
}

/// How `command` ended within `limit`, and what it printed. The program ends with this
/// future, so a daemon that stops never waits for it.
async fn output_of(command: &TunnelCommand, limit: Duration) -> Result<Output, OutputError> {
    let mut command = tokio::process::Command::from(command.as_std());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    no_window(command.as_std_mut());
    let mut child = command.spawn().map_err(OutputError::Io)?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let ended = async {
        let (stdout, stderr) = tokio::try_join!(text_of(stdout), text_of(stderr))?;
        let status = child.wait().await.map_err(OutputError::Io)?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    };
    let ended = tokio::time::timeout(limit, ended).await;
    ended.unwrap_or(Err(OutputError::TooSlow))
}

async fn text_of(pipe: Option<impl AsyncRead + Unpin>) -> Result<Vec<u8>, OutputError> {
    let mut text = Vec::new();
    if let Some(pipe) = pipe {
        let read = pipe.take(SESSION_OUTPUT + 1).read_to_end(&mut text).await;
        let read = u64::try_from(read.map_err(OutputError::Io)?);
        let is_whole = read.is_ok_and(|read| read <= SESSION_OUTPUT);
        return is_whole.then_some(text).ok_or(OutputError::TooMuch);
    }
    Ok(text)
}

/// What `command` prints, when it ends well in time.
async fn run(command: &TunnelCommand) -> Result<String, SweepFailed> {
    let output = output_of(command, SESSION_CALL).await?;
    match TunnelEnd::of(output.status, &output.stderr) {
        Some(end) => Err(SweepFailed::Ended(end)),
        None => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wslc_tunnel_argv_is_fixed() {
        let none = Vec::<String>::new();
        let program = TunnelCommand::new("wslc.exe", none);
        let wsl = WslContainers::new(program, TunnelMarker::new("01ARZ3"));
        let wanted = [
            "system",
            "session",
            "run",
            "env",
            "RALPHY_ENGINE_TUNNEL=01ARZ3",
            "docker",
            "system",
            "dial-stdio",
        ];
        assert_eq!(wsl.tunnel(), TunnelCommand::new("wslc.exe", wanted));
    }
}
