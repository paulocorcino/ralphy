//! The two ways to an engine (ADR-0105 D2).

use bollard::errors::Error as ClientError;
use bollard::{Docker, API_DEFAULT_VERSION};

use crate::{tunnel, Endpoint, Limits, TunnelCommand};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// A Unix socket or a named pipe of this machine.
    Socket(Endpoint),
    /// One child process per connection, whose standard input and output carry
    /// HTTP/1.1 to the engine.
    EngineTunnel(TunnelCommand),
}

impl Transport {
    /// A client that has not negotiated: only `Engine::connect` calls this.
    pub(crate) fn client(&self, limits: &Limits) -> Result<Docker, ClientError> {
        // The client's own limit counts whole seconds and ends at the headers.
        // `client::within` is the real one, so this one comes after it.
        let seconds = limits.call.as_secs().saturating_add(1);
        match self {
            Self::Socket(endpoint) => endpoint.client(seconds),
            Self::EngineTunnel(command) => Docker::connect_with_custom_transport(
                tunnel::pooled(command.clone(), limits),
                Some("http://engine"),
                seconds,
                API_DEFAULT_VERSION,
            ),
        }
    }
}
