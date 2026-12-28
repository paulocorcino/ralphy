//! WSL containers (ADR-0105 D2, D4): the fixed arguments that reach the engine
//! in the session of this account, and the end of the tunnels that a dead
//! daemon left there.

use std::io;
use std::process::Stdio;
use std::time::{Duration, Instant};

use ralphy_proc_util::{no_window, output_within, OutputError};

use crate::{SearchFailed, TunnelCommand, TunnelEnd};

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
    #[error("the program could not start")]
    Start(#[from] io::Error),
    #[error("the program gave no output")]
    Output(#[from] OutputError),
    #[error("the program failed: {0}")]
    Ended(TunnelEnd),
    #[error("the task stopped")]
    Stopped(#[from] tokio::task::JoinError),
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

    /// A command that the session runs, in its virtual machine.
    fn in_session<'a>(&self, command: impl IntoIterator<Item = &'a str>) -> TunnelCommand {
        let run = ["system", "session", "run"];
        self.program.clone().and(run.into_iter().chain(command))
    }

    /// Ends each tunnel of the session with another marker, and says how many.
    pub(crate) async fn end_old_tunnels(self) -> Result<usize, SweepFailed> {
        tokio::task::spawn_blocking(move || self.sweep()).await?
    }

    fn sweep(&self) -> Result<usize, SweepFailed> {
        let listed = self.list()?;
        let old = old_tunnels(&listed, &self.marker);
        if old.is_empty() {
            return Ok(0);
        }
        let killed = run(&self.in_session(["kill"].into_iter().chain(old.iter().copied())));
        if let Err(error) = killed {
            // `kill` fails too when a process ended after the list was read.
            let now = self.list()?;
            let left = old_tunnels(&now, &self.marker);
            if left.iter().any(|process| old.contains(process)) {
                return Err(error);
            }
        }
        Ok(old.len())
    }

    fn list(&self) -> Result<String, SweepFailed> {
        run(&self.in_session(["sh", "-c", LIST_TUNNELS]))
    }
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

/// What `command` prints, when it ends well in time.
fn run(command: &TunnelCommand) -> Result<String, SweepFailed> {
    let mut command = command.as_std();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut command);
    let until = Instant::now() + SESSION_CALL;
    let output = output_within(command.spawn()?, Some(until), SESSION_OUTPUT)?;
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
