//! The facts of each network interface that change rarely: its addresses, its
//! gateway, its MAC address and its link speed (ADR-0107 D14).

use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::{Duration, Instant};

use netdev::interface::state::OperState;

/// How long one list of facts is shown before it is read again.
const FRESH: Duration = Duration::from_secs(10);

/// One IPv4 address with its network mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ipv4 {
    pub address: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub prefix: u8,
}

/// What one interface is connected to. An interface that is not connected has
/// no address: an old one that the system still holds helps nobody.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InterfaceFacts {
    pub connected: bool,
    pub ipv4: Vec<Ipv4>,
    /// Without the link-local ones, which every interface has.
    pub ipv6: Vec<Ipv6Addr>,
    /// The router of the default route, when this interface has one.
    pub gateway: Option<Ipv4Addr>,
    pub mac: Option<String>,
    pub bits_per_second: Option<u64>,
}

/// The facts of every interface, by its name, read at most once each [`FRESH`].
#[derive(Debug, Default)]
pub(super) struct Kept(Option<(Instant, Vec<(String, InterfaceFacts)>)>);

impl Kept {
    /// The facts of the interface `name`; `None` when the system does not list it.
    pub(super) fn of(&mut self, name: &str, now: Instant) -> Option<InterfaceFacts> {
        let old = |(at, _): &(Instant, _)| now.duration_since(*at) >= FRESH;
        if self.0.as_ref().is_none_or(old) {
            self.0 = Some((now, read()));
        }
        let (_, all) = self.0.as_ref()?;
        all.iter()
            .find(|(seen, _)| seen == name)
            .map(|(_, facts)| facts.clone())
    }
}

fn read() -> Vec<(String, InterfaceFacts)> {
    netdev::get_interfaces()
        .iter()
        .map(|interface| (name(interface), facts(interface)))
        .collect()
}

/// The name the counters use: the alias on Windows, where `name` is a GUID.
fn name(interface: &netdev::Interface) -> String {
    let alias = interface.friendly_name.as_ref().filter(|_| cfg!(windows));
    alias.unwrap_or(&interface.name).clone()
}

fn facts(interface: &netdev::Interface) -> InterfaceFacts {
    let mac = interface
        .mac_addr
        .map(|mac| mac.to_string())
        .filter(|mac| mac != "00:00:00:00:00:00");
    // A tunnel on Linux gives no state, and works when it has an address.
    let connected = match interface.oper_state {
        OperState::Up => true,
        OperState::Unknown => !interface.ipv4.is_empty(),
        OperState::NotPresent
        | OperState::Down
        | OperState::LowerLayerDown
        | OperState::Testing
        | OperState::Dormant => false,
    };
    if !connected {
        return InterfaceFacts {
            mac,
            ..InterfaceFacts::default()
        };
    }
    let ipv4 = interface.ipv4.iter().map(|net| Ipv4 {
        address: net.addr(),
        mask: net.netmask(),
        prefix: net.prefix_len(),
    });
    InterfaceFacts {
        connected,
        ipv4: ipv4.collect(),
        ipv6: interface
            .ipv6
            .iter()
            .map(netdev::ipnet::Ipv6Net::addr)
            .filter(|address| !address.is_unicast_link_local())
            .collect(),
        gateway: interface
            .gateway
            .as_ref()
            .and_then(|gateway| gateway.ipv4.first().copied()),
        mac,
        bits_per_second: interface.transmit_speed.filter(|speed| *speed > 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi(oper_state: OperState) -> netdev::Interface {
        let net = |text: &str| text.parse().expect("an IPv4 network");
        let net6 = |text: &str| text.parse().expect("an IPv6 network");
        netdev::Interface {
            oper_state,
            mac_addr: Some(netdev::MacAddr::new(0x90, 0xde, 0x80, 0, 0, 1)),
            ipv4: vec![net("192.168.101.7/22")],
            ipv6: vec![net6("fe80::1/64"), net6("2001:db8::7/64")],
            transmit_speed: Some(585_000_000),
            ..netdev::Interface::dummy()
        }
    }

    #[test]
    fn a_connected_interface_has_its_mask_and_no_link_local_address() {
        let connected = facts(&wifi(OperState::Up));
        assert!(connected.connected);
        let ipv4 = Ipv4 {
            address: Ipv4Addr::new(192, 168, 101, 7),
            mask: Ipv4Addr::new(255, 255, 252, 0),
            prefix: 22,
        };
        assert_eq!(connected.ipv4, [ipv4]);
        let ipv6: Ipv6Addr = "2001:db8::7".parse().expect("an address");
        assert_eq!(connected.ipv6, [ipv6]);
        assert_eq!(connected.mac.as_deref(), Some("90:de:80:00:00:01"));
        assert_eq!(connected.bits_per_second, Some(585_000_000));
    }

    #[test]
    fn an_interface_that_is_down_keeps_only_its_mac() {
        let down = facts(&wifi(OperState::Down));
        let only_mac = InterfaceFacts {
            mac: Some("90:de:80:00:00:01".to_owned()),
            ..InterfaceFacts::default()
        };
        assert_eq!(down, only_mac);
        assert!(facts(&wifi(OperState::Unknown)).connected, "a tunnel");
    }
}
