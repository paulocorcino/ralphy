//! The address of an engine on this machine (ADR-0105 D6).

use bollard::errors::Error as ClientError;
use bollard::{Docker, API_DEFAULT_VERSION};

/// A socket or a pipe of this machine. [`Endpoint::parse`] is the only way to
/// get one, so an address on another machine is never called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    address: String,
}

/// Why an address is not an [`Endpoint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EndpointRefused {
    /// `tcp://`, `ssh://`, or a pipe that names a server or leaves the pipe folder.
    #[error("not on this machine")]
    NotOnThisMachine,
    /// A Unix socket on Windows, or a named pipe on another system.
    #[error("not a kind of address this system has")]
    NotOnThisSystem,
}

impl Endpoint {
    /// Reads `unix:///<path>` or `npipe:////./pipe/<name>`.
    pub fn parse(text: &str) -> Result<Self, EndpointRefused> {
        if let Some(path) = text.strip_prefix("unix://") {
            if path.starts_with('/') {
                return Self::on_this_system(cfg!(unix), text.to_owned());
            }
            return Err(EndpointRefused::NotOnThisMachine);
        }
        let pipe = text.strip_prefix("npipe://").map(|p| p.replace('\\', "/"));
        let name = pipe.as_deref().and_then(|p| p.strip_prefix("//./pipe/"));
        match name {
            Some(name) if is_pipe_name(name) => {
                Self::on_this_system(cfg!(windows), format!("npipe:////./pipe/{name}"))
            }
            _ => Err(EndpointRefused::NotOnThisMachine),
        }
    }

    pub(crate) fn address(&self) -> &str {
        &self.address
    }

    fn on_this_system(usable: bool, address: String) -> Result<Self, EndpointRefused> {
        if usable {
            Ok(Self { address })
        } else {
            Err(EndpointRefused::NotOnThisSystem)
        }
    }

    #[cfg(unix)]
    pub(crate) fn client(&self, seconds: u64) -> Result<Docker, ClientError> {
        Docker::connect_with_unix(&self.address, seconds, API_DEFAULT_VERSION)
    }

    #[cfg(windows)]
    pub(crate) fn client(&self, seconds: u64) -> Result<Docker, ClientError> {
        Docker::connect_with_named_pipe(&self.address, seconds, API_DEFAULT_VERSION)
    }
}

/// Windows resolves `..` in `\\.\pipe\..\UNC\server`, so a name has one part.
fn is_pipe_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && name != "." && name != ".."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_address_of_this_machine_is_an_endpoint() {
        let here = |usable: bool, address: &str| {
            if usable {
                let address = address.to_owned();
                return Ok(Endpoint { address });
            }
            Err(EndpointRefused::NotOnThisSystem)
        };
        let away = || Err(EndpointRefused::NotOnThisMachine);
        let rows = [
            (
                "unix:///var/run/docker.sock",
                here(cfg!(unix), "unix:///var/run/docker.sock"),
            ),
            (
                "npipe:////./pipe/docker_engine",
                here(cfg!(windows), "npipe:////./pipe/docker_engine"),
            ),
            (
                r"npipe://\\.\pipe\docker_engine",
                here(cfg!(windows), "npipe:////./pipe/docker_engine"),
            ),
            ("npipe:////server/pipe/docker_engine", away()),
            ("npipe:////./pipe/../UNC/server/pipe/docker_engine", away()),
            (r"npipe:////./pipe/..\UNC\server\pipe\x", away()),
            ("npipe:////./pipe/", away()),
            ("npipe:////./pipe/..", away()),
            ("unix://docker.sock", away()),
            ("tcp://127.0.0.1:2375", away()),
            ("ssh://user@server", away()),
            ("", away()),
        ];
        for (text, wanted) in rows {
            assert_eq!(Endpoint::parse(text), wanted, "{text}");
        }
    }
}
