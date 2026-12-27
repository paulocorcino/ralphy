//! The ports of Windows that lead to a WSL container (ADR-0105 D19). Its engine runs in
//! a virtual machine and knows only the port of that machine, which nothing outside
//! reaches. `wslc` writes the real one in a label of the container.

use std::collections::HashMap;
use std::net::IpAddr;

use serde::Deserialize;
use serde_json::Value;

use super::{Port, Protocol};
use crate::EngineKind;

const LABEL: &str = "com.microsoft.wsl.container.metadata";
/// A port takes about 120 bytes of the label (`wslc` 3.0.5).
const LONGEST: usize = 64 * 1024;

#[derive(Deserialize)]
struct Metadata {
    #[serde(rename = "V1")]
    first_version: FirstVersion,
}

#[derive(Deserialize)]
struct FirstVersion {
    /// Each one is read alone: a wrong one takes only itself away.
    #[serde(rename = "Ports")]
    ports: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Mapping {
    binding_address: IpAddr,
    /// 0 is a port that Windows chose: the label does not say which one.
    host_port: u16,
    vm_port: u16,
    container_port: u16,
    /// The number of the protocol in an IP header.
    protocol: u8,
    /// The number of the address family in Windows.
    family: u16,
}

impl Mapping {
    /// Whoever makes a container can write the label, so it counts only for a port that
    /// the engine reports too.
    fn is_of(&self, port: &Port) -> bool {
        let family = if self.binding_address.is_ipv4() {
            2
        } else {
            23
        };
        let protocol = match port.protocol {
            Some(Protocol::Tcp) => 6,
            Some(Protocol::Udp) => 17,
            Some(Protocol::Sctp) | None => return false,
        };
        port.public == Some(self.vm_port)
            && (port.private, protocol, family) == (self.container_port, self.protocol, self.family)
    }

    /// With an address and no port, for one that Windows chose.
    fn on_windows(&self, port: &Port) -> Port {
        Port {
            public: Some(self.host_port).filter(|port| *port != 0),
            ip: Some(self.binding_address.to_string()),
            ..port.clone()
        }
    }
}

/// `ports` of an engine of this `kind` as the host has them. A port of a WSL container
/// that `labels` do not lead to Windows is one that is not published: the port in the
/// virtual machine is never shown.
pub(super) fn on_the_host(
    kind: EngineKind,
    ports: Vec<Port>,
    labels: &HashMap<String, String>,
) -> Vec<Port> {
    if kind != EngineKind::WslContainers {
        return ports;
    }
    let mappings = labels.get(LABEL).map(|label| mappings(label));
    let mappings = mappings.unwrap_or_default();
    let mut shown: Vec<Port> = Vec::new();
    for port in ports {
        let mapping = mappings.iter().find(|mapping| mapping.is_of(&port));
        let port = mapping.map_or_else(|| unpublished(&port), |found| found.on_windows(&port));
        // Two ports of the virtual machine can lose what tells them apart.
        if !shown.contains(&port) {
            shown.push(port);
        }
    }
    shown
}

fn unpublished(port: &Port) -> Port {
    Port {
        public: None,
        ip: None,
        ..port.clone()
    }
}

/// None for a label that is too long, or of a form that is not known.
fn mappings(label: &str) -> Vec<Mapping> {
    if label.len() > LONGEST {
        return Vec::new();
    }
    let Ok(metadata) = serde_json::from_str::<Metadata>(label) else {
        return Vec::new();
    };
    let ports = metadata.first_version.ports.into_iter();
    ports
        .filter_map(|port| serde_json::from_value(port).ok())
        .collect()
}
