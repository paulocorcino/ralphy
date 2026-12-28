//! An address where an engine of this machine may answer.

use tokio::time::Instant;

use crate::state::Failure;
use crate::{Endpoint, Engine, EngineCause, EngineError, EngineFacts, EngineKind};
use crate::{Limits, Transport, TunnelCommand};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// What a person may read: it holds no user and no password.
    address: String,
    target: Result<Transport, Failure>,
    named: bool,
    installed: bool,
}

/// An engine that answered, and what it says about itself.
#[derive(Debug, Clone)]
pub(crate) struct Reached {
    pub(crate) engine: Engine,
    pub(crate) facts: EngineFacts,
}

impl Place {
    /// An address that an engine uses when nobody changed it.
    pub fn usual(address: &str) -> Self {
        let endpoint = Endpoint::parse(address);
        Self {
            address: without_user(address),
            target: endpoint.map(Transport::Socket).map_err(Failure::from),
            named: false,
            installed: false,
        }
    }

    /// An address that the settings of the operator name.
    pub fn named(address: &str) -> Self {
        Self {
            named: true,
            ..Self::usual(address)
        }
    }

    /// The engine at the other end of an engine tunnel.
    pub fn tunnel(command: TunnelCommand) -> Self {
        Self {
            address: "engine tunnel".to_owned(),
            target: Ok(Transport::EngineTunnel(command)),
            named: false,
            installed: false,
        }
    }

    /// The same place, whose engine has its program on this machine when
    /// `installed`. A missing socket is then one that is off.
    #[must_use]
    pub fn with_program(mut self, installed: bool) -> Self {
        self.installed = installed;
        self
    }

    pub(crate) fn address(&self) -> &str {
        &self.address
    }

    /// How the place is reached; `None` for one that is never called.
    pub(crate) fn transport(&self) -> Option<Transport> {
        self.target.as_ref().ok().cloned()
    }

    pub(crate) fn is_named(&self) -> bool {
        self.named
    }

    pub(crate) fn has_program(&self) -> bool {
        self.installed
    }

    /// Whether both lead to the same address.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.target == other.target && (self.target.is_ok() || self.address == other.address)
    }

    /// The kind to show while the engine itself does not say it.
    pub(crate) fn expected_kind(&self) -> EngineKind {
        if matches!(self.target, Ok(Transport::EngineTunnel(_))) {
            return EngineKind::WslContainers;
        }
        let address = self.address.to_ascii_lowercase();
        if address.contains("podman") {
            EngineKind::Podman
        } else if address.contains("windowsengine") {
            EngineKind::DockerWindows
        } else {
            EngineKind::DockerLinux
        }
    }

    /// Asks the engine who it is. A refused address is never called.
    pub(crate) async fn reach(&self, limits: &Limits, until: Instant) -> Result<Reached, Failure> {
        let transport = self.target.clone()?;
        let asked = async {
            let engine = Engine::connect(transport, *limits).await?;
            let facts = engine.facts().await?;
            Ok(Reached { engine, facts })
        };
        match tokio::time::timeout_at(until, asked).await {
            Ok(reached) => reached.map_err(|error: EngineError| error.into()),
            Err(_elapsed) => Err(EngineError::from(EngineCause::TimedOut).into()),
        }
    }
}

/// The address with no user, no password and, for one of a network, no path.
fn without_user(address: &str) -> String {
    let (scheme, rest) = address.split_once("://").unwrap_or(("", address));
    let rest = rest.rsplit('@').next().unwrap_or(rest);
    let shown = if matches!(scheme, "unix" | "npipe") {
        rest
    } else {
        rest.split(['/', '?', '#']).next().unwrap_or(rest)
    };
    if scheme.is_empty() {
        shown.to_owned()
    } else {
        format!("{scheme}://{shown}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_address_holds_no_user_and_no_password() {
        let rows = [
            ("ssh://root:secret@build.example", "ssh://build.example"),
            (
                "tcp://u:se/cr@et@10.0.0.7:2376/x?k=v",
                "tcp://10.0.0.7:2376",
            ),
            ("me:secret@10.0.0.7:2375", "10.0.0.7:2375"),
            ("unix:///var/run/docker.sock", "unix:///var/run/docker.sock"),
            ("npipe:////server/pipe/x", "npipe:////server/pipe/x"),
        ];
        for (address, shown) in rows {
            assert_eq!(Place::named(address).address(), shown, "{address}");
        }
    }
}
