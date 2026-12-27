//! The end of the processes of a shell. The engine has no call for it, and the
//! end of the client leaves them in the container (ADR-0105 D15).

use bollard::query_parameters::InspectContainerOptions;

use super::ShellToken;
use crate::exec::names_no_program;
use crate::{Engine, EngineCause, EngineError, EngineText};

const NO_CONTAINER: EngineCause = EngineCause::Refused { status: 404 };
/// How the script starts its line for a tool that the image has not.
const NO_TOOL: &str = "no ";

/// Ends the processes that hold the token `$1` and those of their sessions, and
/// prints how many are left. It is the script that was measured (spike D8): never
/// session 0, never the session of PID 1. Without one of its tools it would find
/// no process, so it stops before the count.
const SCRIPT: &str = r#"token=$1
for tool in cat grep sleep; do
  command -v "$tool" >/dev/null || { echo "no $tool"; exit 1; }
done
stat_of() { s=$(cat "$1/stat" 2>/dev/null); s=${s##*) }; set -- $s; state=$1; sid=$4; }
holds() { grep -qF "RALPHY_SHELL=$token" "$1/environ" 2>/dev/null; }
stat_of /proc/1; first=$sid; sids=" "
matches() {
  holds "$1" && return 0
  case "$sids" in *" $sid "*) return 0 ;; esac
  return 1
}
for p in /proc/[0-9]*; do
  holds "$p" || continue
  stat_of "$p"
  case "$sid" in ""|0|"$first") ;; *) sids="$sids$sid " ;; esac
  kill -HUP "${p#/proc/}" 2>/dev/null && echo "HUP ${p#/proc/}"
done
sleep 2
for p in /proc/[0-9]*; do
  stat_of "$p"
  [ -n "$sid" ] && [ "$state" != Z ] && matches "$p" || continue
  kill -KILL "${p#/proc/}" 2>/dev/null && echo "KILL ${p#/proc/}"
done
sleep 1
left=0
for p in /proc/[0-9]*; do
  stat_of "$p"
  [ -n "$sid" ] && [ "$state" != Z ] && matches "$p" && left=$((left+1))
done
echo "sessions$sids"; echo "left $left""#;

/// The shell may still run in its container.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShellStays {
    #[error("{0} processes of the shell are left")]
    Left(u32),
    /// The container has no `sh` or no tool of the script, with what the engine
    /// said about it.
    #[error("the image has not the tools to end a shell")]
    NoTool(Option<EngineText>),
    /// The script did not come to its end.
    #[error("the cleanup of the shell gave no result")]
    NoResult,
    #[error(transparent)]
    Engine(#[from] EngineError),
}

impl ShellStays {
    /// Whether another try has the same end: an image does not get a new tool.
    pub fn is_final(&self) -> bool {
        matches!(self, Self::NoTool(_))
    }

    /// The words of the engine.
    pub fn text(&self) -> Option<&EngineText> {
        match self {
            Self::NoTool(text) => text.as_ref(),
            Self::Engine(error) => error.text(),
            Self::Left(_) | Self::NoResult => None,
        }
    }
}

impl Engine {
    /// Ends the shell of `token` in the container `id`. A container that does not
    /// run has no shell.
    pub async fn end_shell(&self, id: &str, token: &ShellToken) -> Result<(), ShellStays> {
        let Err(stays) = self.clean_up(id, token).await else {
            return Ok(());
        };
        match self.is_running(id).await {
            Ok(false) => Ok(()),
            Ok(true) | Err(_) => Err(stays),
        }
    }

    async fn clean_up(&self, id: &str, token: &ShellToken) -> Result<(), ShellStays> {
        let command = vec!["sh", "-c", SCRIPT, "ralphy", token.as_str()];
        let exec = self.exec(id, command).await?;
        let printed = exec.output().await.map_err(without_program)?;
        match left(&printed) {
            Some(0) => return Ok(()),
            Some(left) => return Err(ShellStays::Left(left)),
            None => {}
        }
        if printed.starts_with(NO_TOOL) {
            return Err(ShellStays::NoTool(None));
        }
        // An engine gives these codes for a program that it cannot start.
        match exec.code().await? {
            Some(126 | 127) => Err(ShellStays::NoTool(EngineText::of(&printed))),
            _ => Err(ShellStays::NoResult),
        }
    }

    async fn is_running(&self, id: &str) -> Result<bool, EngineError> {
        let options = None::<InspectContainerOptions>;
        let inspected = self.docker().inspect_container(id, options);
        match self.call(inspected).await {
            Ok(container) => Ok(container.state.and_then(|state| state.running) == Some(true)),
            Err(error) if *error.cause() == NO_CONTAINER => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// An engine can refuse to start a program that is not there.
fn without_program(error: EngineError) -> ShellStays {
    match error.text() {
        Some(text) if names_no_program(text) => ShellStays::NoTool(Some(text.clone())),
        _ => error.into(),
    }
}

/// The number on the last line of the script.
fn left(printed: &str) -> Option<u32> {
    let last = printed.trim_end().lines().last()?;
    last.strip_prefix("left ")?.parse().ok()
}
