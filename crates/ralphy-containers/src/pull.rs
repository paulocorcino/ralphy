//! The command that pulls an image (ADR-0105 D15). The program of the engine runs it in
//! a console, with the logins that the operator gave that program.

use crate::shell::address;
use crate::{EngineCause, EngineError, EngineKind};
use crate::{FoundEngine, ImageReference, Transport, TunnelCommand};

/// No console was opened for a pull.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PullRefused {
    #[error("{0} is not installed")]
    NoProgram(&'static str),
    #[error(transparent)]
    Engine(#[from] EngineError),
}

impl FoundEngine {
    pub fn pull(&self, image: &ImageReference) -> Result<TunnelCommand, PullRefused> {
        let Some((engine, facts)) = self.answered() else {
            return Err(EngineError::from(EngineCause::NotReachable).into());
        };
        let program = self.program().cloned();
        let program = program.ok_or(PullRefused::NoProgram(facts.kind.program()))?;
        Ok(program.and(pull_arguments(facts.kind, engine.transport(), image)))
    }
}

fn pull_arguments<'a>(
    kind: EngineKind,
    transport: &'a Transport,
    image: &'a ImageReference,
) -> Vec<&'a str> {
    let mut argv = address(kind, transport);
    argv.extend(["pull", image.as_str()]);
    argv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Endpoint;

    #[test]
    fn the_pull_argv_is_fixed_for_each_engine() {
        let endpoint = if cfg!(windows) {
            "npipe:////./pipe/docker_engine"
        } else {
            "unix:///var/run/docker.sock"
        };
        let socket = Transport::Socket(Endpoint::parse(endpoint).expect("a local address"));
        let tunnel = Transport::EngineTunnel(TunnelCommand::new("wslc", ["system"]));
        let image = ImageReference::parse("ghcr.io/a/b:1").expect("it fits");
        let last = ["pull", "ghcr.io/a/b:1"];
        let docker = [&["-H", endpoint][..], &last].concat();
        let podman = [&["--remote", "--url", endpoint][..], &last].concat();
        for (kind, transport, argv) in [
            (EngineKind::WslContainers, &tunnel, last.to_vec()),
            (EngineKind::Podman, &socket, podman),
            (EngineKind::DockerWindows, &socket, docker.clone()),
            (EngineKind::DockerLinux, &socket, docker),
        ] {
            assert_eq!(pull_arguments(kind, transport, &image), argv, "{kind:?}");
        }
    }
}
