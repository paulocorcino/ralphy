//! The closed list of engine kinds (ADR-0105 D2).

use bollard::models::SystemVersion;
use serde::Serialize;

use crate::Transport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EngineKind {
    DockerLinux,
    /// Docker with Windows containers.
    DockerWindows,
    Podman,
    WslContainers,
}

impl EngineKind {
    /// What the engine reports. The engine of a WSL containers session is a
    /// plain Docker Engine by its own words, so there the transport decides.
    pub(crate) fn of(version: &SystemVersion, transport: &Transport) -> Self {
        let parts = version.components.as_deref().unwrap_or_default();
        if parts.iter().any(|part| part.name == "Podman Engine") {
            return Self::Podman;
        }
        if version.os.as_deref() == Some("windows") {
            return Self::DockerWindows;
        }
        match transport {
            Transport::Socket(_) => Self::DockerLinux,
            Transport::EngineTunnel(_) => Self::WslContainers,
        }
    }

    /// The name of its command-line program.
    pub fn program(self) -> &'static str {
        match self {
            Self::DockerLinux | Self::DockerWindows => "docker",
            Self::Podman => "podman",
            Self::WslContainers => "wslc",
        }
    }

    /// Whether no spike measured this kind (ADR-0105 D5): Windows containers,
    /// and Docker Desktop on macOS.
    pub(crate) fn is_experimental(self) -> bool {
        match self {
            Self::DockerWindows => true,
            Self::DockerLinux => cfg!(target_os = "macos"),
            Self::Podman | Self::WslContainers => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Endpoint;

    #[test]
    fn an_engine_on_a_socket_is_docker_with_linux_or_windows_containers() {
        let address = if cfg!(windows) {
            "npipe:////./pipe/docker_engine"
        } else {
            "unix:///var/run/docker.sock"
        };
        let socket = Transport::Socket(Endpoint::parse(address).expect("a local address"));
        for (os, wanted) in [
            ("linux", EngineKind::DockerLinux),
            ("windows", EngineKind::DockerWindows),
        ] {
            let version = SystemVersion {
                os: Some(os.to_owned()),
                ..SystemVersion::default()
            };
            assert_eq!(EngineKind::of(&version, &socket), wanted, "{os}");
        }
    }
}
