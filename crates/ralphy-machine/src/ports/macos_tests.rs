use std::net::IpAddr;

use super::pcblist_n;
use crate::ports::{Fact, Listeners, Reach, Why};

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
    let listeners = pcblist_n(PCBLIST);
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
    let listeners = pcblist_n(CUT);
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
    let listeners = pcblist_n(UNKNOWN_KIND);
    assert_eq!(
        rows(&listeners),
        vec![
            row("0.0.0.0", 22, 1, 0, NETWORK),
            row("127.0.0.1", 5432, 4101, 501, LOCAL),
        ]
    );
    assert_eq!(listeners.cut, None);
}
