//! The UDP sockets of `/proc/net/udp` and `/proc/net/udp6` (proc(5)). The
//! `sock_diag` dump of UDP needs the kernel module `udp_diag`, which a kernel
//! can lack; these files are always there, with no cgroup id. The parser is a
//! pure function, compiled everywhere.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::linux::Socket;
use super::Protocol;

/// `TCP_CLOSE`: a UDP socket with no peer, which takes any sender.
const NO_PEER: &str = "07";

/// The sockets of `text` that take any sender. A line of another shape is
/// left out, as the head line is.
pub fn sockets(text: &str) -> Vec<Socket> {
    text.lines().filter_map(socket).collect()
}

/// One line: `sl local rem st tx:rx tr:when retrnsmt uid timeout inode …`.
fn socket(line: &str) -> Option<Socket> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if *fields.get(3)? != NO_PEER {
        return None;
    }
    let (address, port) = fields.get(1)?.split_once(':')?;
    Some(Socket {
        protocol: Protocol::Udp,
        address: address_of(address)?,
        port: u16::from_str_radix(port, 16)
            .ok()
            .filter(|port| *port != 0)?,
        uid: fields.get(7)?.parse().ok()?,
        inode: fields.get(9)?.parse().ok()?,
        cgroup: None,
    })
}

/// An address in 32-bit words of 8 hex digits, each in the byte order of the machine.
fn address_of(hex: &str) -> Option<IpAddr> {
    let words: Option<Vec<[u8; 4]>> = (0..hex.len())
        .step_by(8)
        .map(|at| u32::from_str_radix(hex.get(at..at + 8)?, 16).ok())
        .map(|word| word.map(u32::to_ne_bytes))
        .collect();
    let bytes = words?.concat();
    match *bytes.as_slice() {
        [a, b, c, d] => Some(IpAddr::V4(Ipv4Addr::new(a, b, c, d))),
        _ => Some(IpAddr::V6(Ipv6Addr::from(
            *bytes.first_chunk::<16>().filter(|_| bytes.len() == 16)?,
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::sockets;
    use crate::ports::Protocol;

    /// `/proc/net/udp` of Linux 6.x: the DNS stub, a socket with a peer, one for
    /// any address, one with no port, and a line cut short.
    const UDP: &str = include_str!("../../tests/fixtures/ports/proc-net-udp.txt");
    const UDP6: &str = include_str!("../../tests/fixtures/ports/proc-net-udp6.txt");

    #[test]
    fn proc_net_udp_gives_each_socket_with_no_peer() {
        let rows: Vec<_> = sockets(UDP)
            .into_iter()
            .chain(sockets(UDP6))
            .map(|s| (s.protocol, s.address.to_string(), s.port, s.uid, s.inode))
            .collect();
        let udp = Protocol::Udp;
        assert_eq!(
            rows,
            [
                (udp, "127.0.0.53".to_owned(), 53, 101, 20_001),
                (udp, "0.0.0.0".to_owned(), 5_353, 1000, 20_003),
                (udp, "::1".to_owned(), 5_353, 1000, 20_005),
            ]
        );
    }
}
