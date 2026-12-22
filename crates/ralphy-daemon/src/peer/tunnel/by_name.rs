//! The attempt by name (ADR-0067, amendment 2026-12-20): a host saved at a
//! private IPv4 address is also dialled at `<name>.local`, and only the host
//! key already trusted for the saved address is accepted there.

use std::net::Ipv4Addr;

use super::TunnelSpec;

/// Which address an `ssh` to a host dials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Attempt {
    /// The destination as the operator saved it.
    #[default]
    Saved,
    /// `<name>.local`, with the key of the saved address.
    ByName,
}

impl Attempt {
    /// The attempt that follows this one when it fails.
    #[must_use]
    pub(super) fn other(self) -> Attempt {
        match self {
            Attempt::Saved => Attempt::ByName,
            Attempt::ByName => Attempt::Saved,
        }
    }
}

/// One DNS label: letters, digits and `-`, not first or last, 63 characters
/// at most. Only such a name is passed to `ssh`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LocalName(String);

impl LocalName {
    pub(super) fn parse(name: &str) -> Option<LocalName> {
        let ok = (1..=63).contains(&name.len())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !name.starts_with('-')
            && !name.ends_with('-');
        ok.then(|| LocalName(name.to_owned()))
    }

    /// The name the local network announces: `<label>.local`.
    pub(super) fn host(&self) -> String {
        format!("{}.local", self.0)
    }
}

/// The first label of a machine name, as `uname -n` or `hostname` prints it:
/// `mac-mini` of `mac-mini.local`. Not checked: [`LocalName::parse`] does that
/// where the name is used.
pub fn first_label(machine: &str) -> &str {
    let machine = machine.trim();
    machine.split('.').next().unwrap_or(machine)
}

/// The private IPv4 address and the port of a destination typed as `addr`,
/// `user@addr` or `ssh://[user@]addr[:port]`. `None` for every other
/// destination: a name, a public address, an alias of the SSH config.
pub fn saved_private_address(destination: &str) -> Option<(Ipv4Addr, u16)> {
    let (rest, url) = match destination.strip_prefix("ssh://") {
        Some(rest) => (rest, true),
        None => (destination, false),
    };
    let host = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
    let (addr, port) = match host.rsplit_once(':') {
        Some((addr, port)) if url => (addr, port.parse::<u16>().ok()?),
        _ => (host, 22),
    };
    let addr: Ipv4Addr = addr.parse().ok()?;
    addr.is_private().then_some((addr, port))
}

/// The name `known_hosts` stores for an address: bare on port 22, else
/// `[addr]:port`.
fn known_hosts_name(addr: Ipv4Addr, port: u16) -> String {
    if port == 22 {
        addr.to_string()
    } else {
        format!("[{addr}]:{port}")
    }
}

/// The `-o` options of the attempt by name for a host saved at `destination`
/// whose machine name is `local_name`, or `None` when the host has no such
/// attempt. Every `ssh` to a host builds its attempt by name here.
pub fn by_name_options(destination: &str, local_name: Option<&str>) -> Option<Vec<String>> {
    let (addr, port) = saved_private_address(destination)?;
    let name = LocalName::parse(local_name?)?;
    Some(vec![
        "-o".to_owned(),
        format!("HostName={}", name.host()),
        "-o".to_owned(),
        format!("HostKeyAlias={}", known_hosts_name(addr, port)),
        "-o".to_owned(),
        "StrictHostKeyChecking=yes".to_owned(),
    ])
}

/// [`by_name_options`] of a tunnel.
pub(super) fn spec_by_name(spec: &TunnelSpec) -> Option<Vec<String>> {
    by_name_options(&spec.destination, spec.local_name.as_deref())
}

/// The address `attempt` dials, as the operator reads it: the saved address,
/// or `<name>.local`.
pub(super) fn dialled(spec: &TunnelSpec, attempt: Attempt) -> String {
    let address = match attempt {
        Attempt::Saved => {
            saved_private_address(&spec.destination).map(|(addr, _)| addr.to_string())
        }
        Attempt::ByName => spec
            .local_name
            .as_deref()
            .and_then(LocalName::parse)
            .map(|name| name.host()),
    };
    address.unwrap_or_else(|| spec.destination.clone())
}

#[cfg(test)]
mod tests;
