use std::collections::HashMap;
use std::net::IpAddr;

use super::linux::{self, Owners};
use super::windows::{self, Family};
use super::{Listener, Reach, Why};
use crate::cgroup::Holder;

const TCP4: &[u8] = include_bytes!("../../tests/fixtures/ports/windows-tcp4.bin");
const TCP6: &[u8] = include_bytes!("../../tests/fixtures/ports/windows-tcp6.bin");
const DUMP: &[u8] = include_bytes!("../../tests/fixtures/ports/linux-sock-diag.bin");
const DUMP_WITHOUT_CGROUP_ID: &[u8] =
    include_bytes!("../../tests/fixtures/ports/linux-sock-diag-no-cgroup-id.bin");
const CGROUP_DIRS: &str = include_str!("../../tests/fixtures/ports/linux-cgroup-dirs.txt");

/// The user of the recorded dump that the daemon runs as.
const OWN_UID: u32 = 2001;

const LOCAL: Reach = Reach::ThisMachine;
const NETWORK: Reach = Reach::Network;

fn ip(text: &str) -> IpAddr {
    text.parse().expect("a literal address")
}

fn windows_rows(bytes: &[u8], family: Family) -> Vec<Listener> {
    windows::table(bytes, family, |_| Err(Why::NotAllowed)).expect("the recorded table")
}

/// The cgroup listing: one `<inode> <path>` line per directory.
fn groups() -> HashMap<u64, String> {
    CGROUP_DIRS
        .lines()
        .map(|line| {
            let (inode, path) = line.split_once(' ').expect("an inode and a path");
            (inode.parse().expect("an inode"), path.to_owned())
        })
        .collect()
}

fn owners(pids: &[(u64, u32)]) -> Owners {
    Owners {
        uid: OWN_UID,
        pids: Ok(pids.iter().copied().collect()),
        groups: groups(),
    }
}

/// The address, the port, the uid and the unit of one Linux row.
type LinuxRow = (IpAddr, u16, Result<u32, Why>, Result<Option<Holder>, Why>);

fn unit(name: &str) -> Holder {
    Holder::Unit(name.to_owned())
}

#[test]
fn windows_table_gives_each_listener_and_its_reach() {
    let mut rows = windows_rows(TCP4, Family::V4);
    rows.extend(windows_rows(TCP6, Family::V6));
    let summary: Vec<(IpAddr, u16, Result<u32, Why>, Reach)> = rows
        .iter()
        .map(|row| (row.address, row.port, row.pid, row.reach))
        .collect();
    let any4 = ip("0.0.0.0");
    let any6 = ip("::");
    let expected = [
        (any4, 135, Ok(1000), NETWORK),
        (any4, 445, Ok(1100), NETWORK),
        (any4, 2179, Ok(1200), NETWORK),
        (any4, 5040, Ok(1300), NETWORK),
        (any4, 5357, Ok(1100), NETWORK),
        (any4, 7680, Ok(1400), NETWORK),
        (any4, 8053, Ok(1500), NETWORK),
        (any4, 49664, Ok(1600), NETWORK),
        (any4, 49665, Ok(1700), NETWORK),
        (any4, 49666, Ok(1800), NETWORK),
        (any4, 49667, Ok(1900), NETWORK),
        (any4, 49668, Ok(2000), NETWORK),
        (any4, 49673, Ok(2100), NETWORK),
        (ip("192.0.2.1"), 139, Ok(1100), NETWORK),
        (ip("192.0.2.2"), 64651, Ok(2200), NETWORK),
        (ip("127.0.0.1"), 7257, Ok(2300), LOCAL),
        (ip("127.0.0.1"), 19294, Ok(2400), LOCAL),
        (ip("127.0.0.1"), 28894, Ok(2500), LOCAL),
        (ip("127.0.0.1"), 62930, Ok(2600), LOCAL),
        (ip("192.0.2.3"), 139, Ok(1100), NETWORK),
        (ip("192.0.2.4"), 139, Ok(1100), NETWORK),
        (any6, 135, Ok(1000), NETWORK),
        (any6, 445, Ok(1100), NETWORK),
        (any6, 2179, Ok(1200), NETWORK),
        (any6, 5357, Ok(1100), NETWORK),
        (any6, 7680, Ok(1400), NETWORK),
        (any6, 49664, Ok(1600), NETWORK),
        (any6, 49665, Ok(1700), NETWORK),
        (any6, 49666, Ok(1800), NETWORK),
        (any6, 49667, Ok(1900), NETWORK),
        (any6, 49668, Ok(2000), NETWORK),
        (any6, 49673, Ok(2100), NETWORK),
        (ip("::1"), 42050, Ok(2700), LOCAL),
        (ip("2001:db8::1"), 41030, Ok(2200), NETWORK),
    ];
    assert_eq!(summary, expected);
    assert!(rows.iter().all(|row| row.service == Err(Why::NotAllowed)));
}

#[test]
fn a_short_windows_table_gives_no_row() {
    let short = TCP4.get(..TCP4.len() - 1).expect("a non-empty table");
    let rows = windows::table(short, Family::V4, |_| Err(Why::NotAllowed));
    assert_eq!(rows, Err(Why::ShortTable));
    assert_eq!(Why::ShortTable.text(), "short table");
    let header_only = TCP6.get(..3).expect("a non-empty table");
    let rows = windows::table(header_only, Family::V6, |_| Err(Why::NotAllowed));
    assert_eq!(rows, Err(Why::ShortTable));
}

#[test]
fn sock_diag_dump_gives_each_listener_and_its_unit() {
    let batch = linux::dump(DUMP);
    assert!(batch.done && batch.cut.is_none(), "{batch:?}");
    let rows = linux::listeners(&batch.sockets, &owners(&[]));
    let summary: Vec<LinuxRow> = rows
        .iter()
        .map(|row| (row.address, row.port, row.uid, row.unit.clone()))
        .collect();
    let ssh = || Ok(Some(unit("ssh.service")));
    let doc4 = ip("192.0.2.1");
    let doc6 = ip("2001:db8::1");
    let expected = [
        (doc4, 443, Ok(2000), ssh()),
        (doc4, 8443, Ok(2000), ssh()),
        (doc4, 10000, Ok(2000), ssh()),
        (doc4, 5443, Ok(2000), ssh()),
        (ip("127.0.0.1"), 7357, Ok(2001), Ok(None)),
        (ip("192.0.2.2"), 53, Ok(2000), Err(Why::GroupNotFound)),
        (doc4, 55473, Ok(2000), ssh()),
        (
            ip("127.0.0.53"),
            53,
            Ok(2002),
            Ok(Some(unit("systemd-resolved.service"))),
        ),
        (doc6, 443, Ok(2000), ssh()),
        (doc6, 8443, Ok(2000), ssh()),
        (doc6, 10000, Ok(2000), ssh()),
        (ip("::"), 1433, Ok(2000), Err(Why::GroupNotFound)),
        (doc6, 45140, Ok(2000), ssh()),
        (
            ip("::"),
            5174,
            Ok(2001),
            Ok(Some(unit("user@2001.service"))),
        ),
        (doc6, 5443, Ok(2000), ssh()),
    ];
    assert_eq!(summary, expected);
    let reaches: Vec<Reach> = rows.iter().map(|row| row.reach).collect();
    assert_eq!(
        reaches.get(4..8),
        Some([LOCAL, NETWORK, NETWORK, LOCAL].as_slice())
    );
}

#[test]
fn a_truncated_sock_diag_message_stops_the_parse() {
    let first = u32::from_ne_bytes(*DUMP.first_chunk().expect("a message header"));
    let message = usize::try_from(first).expect("a small length");
    let mut dump = DUMP.to_vec();
    // The third message says it is longer than the whole buffer.
    let third = dump
        .get_mut(2 * message..2 * message + 4)
        .expect("three messages");
    third.copy_from_slice(
        &u32::try_from(DUMP.len())
            .expect("a small dump")
            .to_ne_bytes(),
    );
    let batch = linux::dump(&dump);
    let ports: Vec<u16> = batch.sockets.iter().map(|socket| socket.port).collect();
    assert_eq!(ports, [443, 8443]);
    assert_eq!(batch.cut, Some(Why::ShortTable));
    assert!(!batch.done);
}

#[test]
fn a_kernel_without_cgroup_id_gives_an_unknown_owner() {
    let batch = linux::dump(DUMP_WITHOUT_CGROUP_ID);
    assert!(batch.done && batch.cut.is_none(), "{batch:?}");
    let rows = linux::listeners(&batch.sockets, &owners(&[]));
    assert_eq!(rows.len(), 15);
    assert!(
        rows.iter().all(|row| row.unit == Err(Why::NoCgroupId)),
        "{rows:?}"
    );
    assert_eq!(
        Why::NoCgroupId.text(),
        "this kernel does not name the owner"
    );
}

#[test]
fn only_own_user_sockets_get_a_pid() {
    let batch = linux::dump(DUMP);
    // Inode 30005 is the socket of uid 2001 on port 7357; 30014 is uid 2001's
    // socket on port 5174 that no process of the user holds.
    let rows = linux::listeners(&batch.sockets, &owners(&[(30005, 4100)]));
    let pids: Vec<(u16, Result<u32, Why>)> = rows.iter().map(|row| (row.port, row.pid)).collect();
    let other = Err(Why::OtherUser);
    assert_eq!(
        pids,
        [
            (443, other),
            (8443, other),
            (10000, other),
            (5443, other),
            (7357, Ok(4100)),
            (53, other),
            (55473, other),
            (53, other),
            (443, other),
            (8443, other),
            (10000, other),
            (1433, other),
            (45140, other),
            (5174, Err(Why::NoProcess)),
            (5443, other),
        ]
    );
}
