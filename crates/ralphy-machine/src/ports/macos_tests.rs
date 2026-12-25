use std::net::IpAddr;

use super::pcblist_n;
use crate::ports::{Fact, Listeners, Protocol, Reach, Why};

const PCBLIST: &[u8] = include_bytes!("../../tests/fixtures/ports/macos/pcblist-n.bin");
const CUT: &[u8] = include_bytes!("../../tests/fixtures/ports/macos/pcblist-n-cut.bin");
const UNKNOWN_KIND: &[u8] =
    include_bytes!("../../tests/fixtures/ports/macos/pcblist-n-unknown-kind.bin");

const LOCAL: Reach = Reach::ThisMachine;
const NETWORK: Reach = Reach::Network;

/// The address, the port, the pid, the uid and the reach of one row.
type Row = (IpAddr, u16, Fact<u32>, Fact<u32>, Reach);

fn rows(listeners: &Listeners) -> Vec<Row> {
    listeners
        .rows
        .iter()
        .map(|row| (row.address, row.port, row.pid, row.uid, row.reach))
        .collect()
}

fn row(address: &str, port: u16, pid: u32, uid: u32, reach: Reach) -> Row {
    (
        address.parse().expect("a literal address"),
        port,
        Ok(pid),
        Ok(uid),
        reach,
    )
}

#[test]
fn pcblist_n_gives_each_listener_and_its_pid() {
    let listeners = pcblist_n(PCBLIST, Protocol::Tcp);
    assert_eq!(
        rows(&listeners),
        vec![
            row("0.0.0.0", 22, 1, 0, NETWORK),
            row("::", 22, 1, 0, NETWORK),
            row("127.0.0.1", 5432, 4101, 501, LOCAL),
            row("192.0.2.10", 8080, 4202, 501, NETWORK),
            row("::1", 7000, 4303, 0, LOCAL),
            row("2001:db8::5", 3000, 4404, 501, NETWORK),
        ],
        "every LISTEN socket, and not the connection to port 443"
    );
    assert_eq!(listeners.cut, None);
    let first = listeners.rows.first().expect("the first row");
    assert_eq!(first.service, Err(Why::NotOnThisSystem));
    assert_eq!(first.unit, Err(Why::NotOnThisSystem));
}

#[test]
fn a_short_pcblist_n_record_stops_the_walk() {
    let listeners = pcblist_n(CUT, Protocol::Tcp);
    assert_eq!(
        rows(&listeners),
        vec![
            row("0.0.0.0", 22, 1, 0, NETWORK),
            row("::", 22, 1, 0, NETWORK),
            row("127.0.0.1", 5432, 4101, 501, LOCAL),
        ]
    );
    assert_eq!(listeners.cut, Some(Why::ShortRecord));
    assert_eq!(Why::ShortRecord.text(), "short record");
}

#[test]
fn an_unknown_pcblist_n_kind_is_skipped() {
    let listeners = pcblist_n(UNKNOWN_KIND, Protocol::Tcp);
    assert_eq!(
        rows(&listeners),
        vec![
            row("0.0.0.0", 22, 1, 0, NETWORK),
            row("127.0.0.1", 5432, 4101, 501, LOCAL),
        ]
    );
    assert_eq!(listeners.cut, None);
}

#[test]
fn a_pcblist_n_connection_counts_for_its_listener() {
    let mut buffer = PCBLIST.to_vec();
    // The connection to port 443: its own port follows, and becomes 8080.
    let peer = 443u16.to_be_bytes();
    let at = buffer.windows(2).position(|two| two == peer);
    let own = at.expect("a connection to port 443") + 2;
    let port = buffer.get_mut(own..own + 2).expect("its own port");
    port.copy_from_slice(&8_080u16.to_be_bytes());
    let counts = |buffer: &[u8]| -> Vec<(u16, Fact<u32>)> {
        let rows = pcblist_n(buffer, Protocol::Tcp).rows;
        rows.iter().map(|row| (row.port, row.connections)).collect()
    };
    assert!(counts(PCBLIST).iter().all(|(_, count)| *count == Ok(0)));
    let counted: Vec<_> = counts(&buffer)
        .into_iter()
        .filter(|c| c.1 != Ok(0))
        .collect();
    assert_eq!(counted, [(8_080, Ok(1))]);
}

/// A UDP list has the same first two records, so the TCP list stands in for one.
#[test]
fn a_udp_socket_with_a_peer_is_not_shown() {
    let listeners = pcblist_n(PCBLIST, Protocol::Udp);
    let ports: Vec<u16> = listeners.rows.iter().map(|row| row.port).collect();
    assert_eq!(ports, [22, 22, 5432, 8080, 7000, 3000]);
    let mut buffer = PCBLIST.to_vec();
    let bound = 5_432u16.to_be_bytes();
    let at = buffer.windows(2).position(|two| two == bound);
    let at = at.expect("the socket on port 5432");
    buffer.get_mut(at..at + 2).expect("its port").fill(0);
    let rest = pcblist_n(&buffer, Protocol::Udp).rows;
    assert_eq!(
        rest.len(),
        5,
        "a socket with no port is not shown: {rest:?}"
    );
    let mut rows = listeners.rows.iter();
    assert!(rows.all(|r| r.protocol == Protocol::Udp && r.connections == Err(Why::NoConnections)));
}
