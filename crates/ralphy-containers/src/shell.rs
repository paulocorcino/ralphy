//! A shell in a container (ADR-0105 D15): the program of the engine that opens
//! it in a console, and the end of its processes after that console.

use serde::Serialize;

use crate::{Engine, EngineCause, EngineError, EngineKind, FoundEngine, Transport, TunnelCommand};

mod cleanup;

pub use cleanup::ShellStays;

/// The variable that marks each process of a shell.
const MARKER: &str = "RALPHY_SHELL";
const TOKEN_BYTES: usize = 16;

/// Which console a shell belongs to: random, and not a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellToken(String);

impl ShellToken {
    pub fn of(random: [u8; TOKEN_BYTES]) -> Self {
        Self(format!("{:032x}", u128::from_be_bytes(random)))
    }

    /// The token that [`ShellToken::as_str`] gave, or `None` for another text.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let fits = text.len() == TOKEN_BYTES * 2 && text.bytes().all(hex);
        fits.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether a shell can be opened in the containers of an engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum ShellOffer {
    Ready,
    /// The command-line program of the engine is not on this machine.
    NoProgram {
        program: &'static str,
    },
}

/// A shell was not opened.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShellRefused {
    #[error("{0} is not installed")]
    NoProgram(&'static str),
    #[error(transparent)]
    Engine(#[from] EngineError),
}

impl FoundEngine {
    /// `None` for an engine that did not answer the search.
    pub(crate) fn shell_offer(&self) -> Option<ShellOffer> {
        let (_, facts) = self.answered()?;
        let program = facts.kind.program();
        Some(match self.program() {
            Some(_) => ShellOffer::Ready,
            None => ShellOffer::NoProgram { program },
        })
    }

    /// The command that opens a shell in the container `id`, for a terminal. It
    /// asks the engine which shell the container has.
    pub async fn shell(&self, id: &str, token: &ShellToken) -> Result<TunnelCommand, ShellRefused> {
        let Some((engine, facts)) = self.answered() else {
            return Err(EngineError::from(EngineCause::NotReachable).into());
        };
        let program = self.program().cloned();
        let program = program.ok_or(ShellRefused::NoProgram(facts.kind.program()))?;
        let shell = engine.first_shell(facts.kind, id).await?;
        let command = program.and(address(facts.kind, engine.transport()));
        Ok(command.and(shell_arguments(id, token, shell)))
    }
}

/// The arguments that name the engine. `wslc` has one engine for each account.
fn address(kind: EngineKind, transport: &Transport) -> Vec<&str> {
    let Transport::Socket(endpoint) = transport else {
        return Vec::new();
    };
    match kind {
        EngineKind::DockerLinux | EngineKind::DockerWindows => vec!["-H", endpoint.address()],
        // Podman 3.4.4 does not read `--url` without `--remote` (measured).
        EngineKind::Podman => vec!["--remote", "--url", endpoint.address()],
        EngineKind::WslContainers => Vec::new(),
    }
}

fn shell_arguments(id: &str, token: &ShellToken, shell: &str) -> [String; 6] {
    let marker = format!("{MARKER}={}", token.0);
    ["exec", "-it", "-e", &marker, id, shell].map(str::to_owned)
}

impl Engine {
    /// The better shell when the container has it, else the one that every image
    /// with a shell has.
    async fn first_shell(&self, kind: EngineKind, id: &str) -> Result<&'static str, EngineError> {
        let (better, run, other) = match kind {
            EngineKind::DockerWindows => ("powershell", "-Command", "cmd"),
            EngineKind::DockerLinux | EngineKind::Podman | EngineKind::WslContainers => {
                ("bash", "-c", "sh")
            }
        };
        let has = self.runs(id, vec![better, run, "exit 0"]).await?;
        Ok(if has { better } else { other })
    }

    /// Whether `command` ends well. An engine refuses to start a program that is
    /// not there, or gives it an exit code.
    async fn runs(&self, id: &str, command: Vec<&str>) -> Result<bool, EngineError> {
        let exec = self.exec(id, command).await?;
        match exec.output().await {
            Ok(_) => Ok(exec.code().await? == Some(0)),
            Err(error) if matches!(error.cause(), EngineCause::Refused { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Endpoint;

    #[test]
    fn the_shell_argv_is_fixed_for_each_engine() {
        let endpoint = if cfg!(windows) {
            "npipe:////./pipe/docker_engine"
        } else {
            "unix:///var/run/docker.sock"
        };
        let socket = Transport::Socket(Endpoint::parse(endpoint).expect("a local address"));
        let tunnel = TunnelCommand::new("wslc", ["system"]);
        let token = ShellToken::of([0xab; TOKEN_BYTES]);
        let docker = ["-H", endpoint];
        let podman = ["--remote", "--url", endpoint];
        let rows = [
            (EngineKind::DockerLinux, &socket, &docker[..]),
            (EngineKind::DockerWindows, &socket, &docker),
            (EngineKind::Podman, &socket, &podman),
            (
                EngineKind::WslContainers,
                &Transport::EngineTunnel(tunnel),
                &[],
            ),
        ];
        let marker = format!("RALPHY_SHELL={}", "ab".repeat(16));
        for (kind, transport, engine) in rows {
            let mut argv = address(kind, transport)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            argv.extend(shell_arguments("c1", &token, "bash"));
            let shell = ["exec", "-it", "-e", &marker, "c1", "bash"];
            assert_eq!(argv, [engine, &shell].concat(), "{kind:?}");
        }
    }

    #[test]
    fn only_a_token_is_read_back_as_one() {
        let token = ShellToken::of([7; TOKEN_BYTES]);
        assert_eq!(ShellToken::parse(token.as_str()), Some(token));
        for text in ["", "07", &"G7".repeat(16), &"07".repeat(17)] {
            assert_eq!(ShellToken::parse(text), None, "{text}");
        }
    }
}
