//! The end of the processes of a shell. The engine has no call for it, and the
//! end of the client leaves them in the container (ADR-0105 D15).

use bollard::query_parameters::InspectContainerOptions;

use super::ShellToken;
use crate::{Engine, EngineError};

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
    /// The container has no `sh` or no tool of the script, or the script did not come to its end.
    #[error("the cleanup of the shell gave no result")]
    NoResult,
    #[error(transparent)]
    Engine(#[from] EngineError),
}

impl Engine {
    /// Ends the shell of `token` in the container `id`. A container that does not
    /// run has no shell.
    pub async fn end_shell(&self, id: &str, token: &ShellToken) -> Result<(), ShellStays> {
        let command = vec!["sh", "-c", SCRIPT, "ralphy", token.as_str()];
        let exec = match self.exec(id, command).await {
            Err(EngineError::Refused { .. }) if !self.is_running(id).await? => return Ok(()),
            made => made?,
        };
        match left(&exec.output().await?) {
            Some(0) => Ok(()),
            Some(left) => Err(ShellStays::Left(left)),
            None => Err(ShellStays::NoResult),
        }
    }

    async fn is_running(&self, id: &str) -> Result<bool, EngineError> {
        let options = None::<InspectContainerOptions>;
        match self
            .call(self.docker().inspect_container(id, options))
            .await
        {
            Ok(container) => Ok(container.state.and_then(|state| state.running) == Some(true)),
            Err(EngineError::Refused { status: 404 }) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

/// The number on the last line of the script.
fn left(printed: &str) -> Option<u32> {
    let last = printed.trim_end().lines().last()?;
    last.strip_prefix("left ")?.parse().ok()
}
