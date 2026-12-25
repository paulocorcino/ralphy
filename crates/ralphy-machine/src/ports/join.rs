//! What several sockets say of one port (ADR-0107 D16): the connections each
//! listening socket holds, and one row for the IPv4 and the IPv6 socket of a
//! program. Pure functions, compiled everywhere.

use std::cmp::Reverse;
use std::net::IpAddr;

use super::{Listener, Protocol, Reach};

/// This machine's end of an open TCP connection.
pub type End = (IpAddr, u16);

/// One port of a program: its row, and every address it listens on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    /// The socket most reachable; its connections are those of every address.
    pub listener: Listener,
    pub addresses: Vec<IpAddr>,
}

/// Gives each TCP socket of `rows` the count of the connections it took.
pub fn count_connections(rows: &mut [Listener], ends: &[End]) {
    for row in rows.iter_mut().filter(|r| r.protocol == Protocol::Tcp) {
        row.connections = Ok(0);
    }
    for end in ends {
        if let Some(Ok(count)) = taker(rows, *end).map(|row| &mut row.connections) {
            *count = count.saturating_add(1);
        }
    }
}

/// The socket that took the connection at `end`: the one on that address, else
/// the one on every address of its family, else the one on `::`, which takes
/// IPv4 too.
fn taker(rows: &mut [Listener], (address, port): End) -> Option<&mut Listener> {
    let address = address.to_canonical();
    let rank = |row: &Listener| {
        let own = row.address.to_canonical();
        if own == address {
            Some(0)
        } else if !own.is_unspecified() {
            None
        } else if own.is_ipv4() == address.is_ipv4() {
            Some(1)
        } else {
            own.is_ipv6().then_some(2)
        }
    };
    rows.iter_mut()
        .filter(|row| row.protocol == Protocol::Tcp && row.port == port)
        .filter_map(|row| rank(row).map(|rank| (rank, row)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, row)| row)
}

/// The ports of `rows`, by number: one per port, protocol and holder.
pub fn ports(mut rows: Vec<Listener>) -> Vec<Port> {
    rows.sort_by_key(|row| {
        let reach = Reverse((row.reach == Reach::Network, row.address.is_unspecified()));
        (row.port, row.protocol, reach, row.address)
    });
    let mut ports: Vec<Port> = Vec::new();
    for row in rows {
        match ports
            .iter_mut()
            .rev()
            .find(|port| same(&port.listener, &row))
        {
            Some(port) => port.add(row),
            None => ports.push(Port {
                addresses: vec![row.address],
                listener: row,
            }),
        }
    }
    ports
}

/// Whether two sockets are one port of one holder. A holder with no PID is the
/// same one only when its unit or container is known.
fn same(a: &Listener, b: &Listener) -> bool {
    let holder = |row: &Listener| (row.port, row.protocol, row.pid, row.uid);
    let known = a.pid.is_ok() || matches!(a.unit, Ok(Some(_)));
    known && holder(a) == holder(b) && a.unit == b.unit
}

impl Port {
    fn add(&mut self, row: Listener) {
        if !self.addresses.contains(&row.address) {
            self.addresses.push(row.address);
        }
        let shown = &mut self.listener;
        if let (Ok(count), Ok(more)) = (&mut shown.connections, row.connections) {
            *count = count.saturating_add(more);
        }
        if shown.service.is_err() {
            shown.service = row.service;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use super::{count_connections, ports};
    use crate::cgroup::Holder;
    use crate::ports::{Fact, Listener, Protocol, Reach, Why};

    fn ip(text: &str) -> IpAddr {
        text.parse().expect("a literal address")
    }

    fn socket(protocol: Protocol, address: &str, port: u16, pid: u32) -> Listener {
        Listener {
            port,
            protocol,
            address: ip(address),
            reach: Reach::of(ip(address)),
            pid: Ok(pid),
            uid: Err(Why::NotOnThisSystem),
            service: Err(Why::NotAllowed),
            unit: Err(Why::NotOnThisSystem),
            connections: Err(Why::NoConnections),
        }
    }

    #[test]
    fn a_connection_counts_for_the_socket_that_took_it() {
        let tcp = Protocol::Tcp;
        let mut rows = vec![
            socket(tcp, "0.0.0.0", 80, 1),
            socket(tcp, "::", 80, 1),
            socket(tcp, "127.0.0.1", 80, 2),
            socket(tcp, "::", 90, 3),
            socket(tcp, "192.0.2.1", 91, 3),
            socket(tcp, "::ffff:127.0.0.1", 92, 3),
            socket(Protocol::Udp, "0.0.0.0", 80, 4),
        ];
        let ends = [
            (ip("127.0.0.1"), 80),
            (ip("192.0.2.1"), 80),
            (ip("2001:db8::1"), 80),
            (ip("2001:db8::1"), 80),
            // A socket on `::` takes IPv4, as itself or mapped into IPv6.
            (ip("192.0.2.1"), 90),
            (ip("::ffff:192.0.2.1"), 90),
            // Not on the address of the listener, and no listener at all.
            (ip("192.0.2.9"), 91),
            // A listener on a mapped address, as a JVM opens one.
            (ip("::ffff:127.0.0.1"), 92),
            (ip("192.0.2.1"), 50_000),
        ];
        count_connections(&mut rows, &ends);
        let counts: Vec<Fact<u32>> = rows.iter().map(|row| row.connections).collect();
        let mapped = Reach::of(ip("::ffff:127.0.0.1"));
        assert_eq!(mapped, Reach::ThisMachine);
        let udp = Err(Why::NoConnections);
        assert_eq!(counts, [Ok(1), Ok(2), Ok(1), Ok(2), Ok(0), Ok(1), udp]);
    }

    #[test]
    fn the_sockets_of_one_port_and_holder_are_one_row() {
        let tcp = Protocol::Tcp;
        let mut rows = vec![
            socket(tcp, "::1", 5_173, 7),
            socket(tcp, "::", 135, 1),
            socket(tcp, "0.0.0.0", 135, 1),
            socket(tcp, "127.0.0.1", 8_080, 7),
            socket(tcp, "192.0.2.1", 8_080, 7),
            socket(tcp, "127.0.0.1", 8_080, 8),
            socket(Protocol::Udp, "0.0.0.0", 135, 1),
        ];
        let count = |row: &mut Listener| row.connections = Ok(2);
        rows.iter_mut()
            .filter(|r| r.protocol == tcp)
            .for_each(count);
        if let Some(row) = rows.get_mut(1) {
            row.service = Ok("RpcSs".to_owned());
        }
        let shown: Vec<_> = ports(rows)
            .into_iter()
            .map(|port| {
                let row = port.listener;
                let all: Vec<String> = port.addresses.iter().map(ToString::to_string).collect();
                (
                    row.port,
                    row.protocol,
                    row.reach,
                    all.join(" "),
                    row.connections,
                    row.service,
                )
            })
            .collect();
        let (local, network) = (Reach::ThisMachine, Reach::Network);
        let none = || Err(Why::NotAllowed);
        let udp = Err(Why::NoConnections);
        let expected = [
            (
                135,
                tcp,
                network,
                "0.0.0.0 ::",
                Ok(4),
                Ok("RpcSs".to_owned()),
            ),
            (135, Protocol::Udp, network, "0.0.0.0", udp, none()),
            (5_173, tcp, local, "::1", Ok(2), none()),
            (8_080, tcp, network, "192.0.2.1 127.0.0.1", Ok(4), none()),
            (8_080, tcp, local, "127.0.0.1", Ok(2), none()),
        ]
        .map(|(port, protocol, reach, all, count, service)| {
            (port, protocol, reach, all.to_owned(), count, service)
        });
        assert_eq!(shown, expected);
    }

    #[test]
    fn sockets_of_a_hidden_process_are_one_row_only_in_one_unit() {
        let hidden = |address: &str, uid: u32, unit: Fact<Option<Holder>>| Listener {
            pid: Err(Why::OtherUser),
            uid: Ok(uid),
            unit,
            ..socket(Protocol::Udp, address, 67, 0)
        };
        let unit = |name: &str| Ok(Some(Holder::Unit(name.to_owned())));
        let none = || Err(Why::NoCgroupId);
        for (first, second, rows) in [
            ((0, unit("a.service")), (0, unit("a.service")), 1),
            ((0, unit("a.service")), (0, unit("b.service")), 2),
            ((0, unit("a.service")), (1, unit("a.service")), 2),
            ((0, none()), (0, none()), 2),
        ] {
            let shown = ports(vec![
                hidden("0.0.0.0", first.0, first.1.clone()),
                hidden("::", second.0, second.1.clone()),
            ]);
            assert_eq!(shown.len(), rows, "{first:?} {second:?}");
        }
    }
}
