//! The `net.inet.tcp.pcblist_n` and `net.inet.udp.pcblist_n` buffers of
//! macOS: an `xinpgen`, then for each socket an `xinpcb_n`, an `xsocket_n`,
//! two `xsockbuf_n`, an `xsockstat_n` and, for TCP, an `xtcpcb_n`, each
//! headed by its length and kind and padded to 8 bytes, then a closing
//! `xinpgen` (`bsd/netinet/in_pcblist.c`). The layout is private to XNU: the
//! mirrors below follow xnu-8019.41.5 (macOS 12), and each record is read
//! only after a check of its length. The walk is a pure function, compiled
//! everywhere.

use std::mem::{offset_of, size_of};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::join::{count_connections, End};
use super::{Listener, Listeners, Protocol, Reach, Why};
use crate::parse::{u16_at, u32_at};

/// `struct xinpgen`, `bsd/netinet/in_pcb.h`, xnu-8019.41.5, under `#pragma pack(4)`.
#[repr(C, packed(4))]
struct XInpGen {
    len: u32,
    count: u32,
    generation: u64,
    socket_generation: u64,
}

/// `struct xinpcb_n`, `bsd/netinet/in_pcb.h`, xnu-8019.41.5, under `#pragma pack(4)`.
/// Each address is a union of `in_addr_4in6` and `in6_addr`, 4-byte aligned.
#[repr(C, packed(4))]
struct XInpcbN {
    len: u32,
    kind: u32,
    inpp: u64,
    foreign_port: u16,
    local_port: u16,
    ppcb: u64,
    generation: u64,
    flags: i32,
    flow: u32,
    vflag: u8,
    ip_ttl: u8,
    ip_p: u8,
    foreign: [u32; 4],
    local: [u32; 4],
    ip_tos: u8,
    depend6: XInpcbNDepend6,
    flowhash: u32,
    flags2: u32,
}

/// The `inp_depend6` member of `struct xinpcb_n`.
#[repr(C, packed(4))]
struct XInpcbNDepend6 {
    hop_limit: u8,
    checksum: i32,
    interface: u16,
    hops: i16,
}

/// `struct xsocket_n`, `bsd/sys/socketvar.h`, xnu-8019.41.5, under `#pragma pack(4)`.
#[repr(C, packed(4))]
struct XSocketN {
    len: u32,
    kind: u32,
    so: u64,
    so_type: i16,
    options: u32,
    linger: i16,
    state: i16,
    pcb: u64,
    protocol: i32,
    family: i32,
    queue: i16,
    incomplete_queue: i16,
    queue_limit: i16,
    timeout: i16,
    error: u16,
    process_group: i32,
    out_of_band_mark: u32,
    uid: u32,
    last_pid: i32,
    effective_pid: i32,
}

/// `struct xtcpcb_n`, `bsd/netinet/tcp_var.h`, xnu-8019.41.5, under `#pragma pack(4)`:
/// the members up to `t_state`, then 41 four-byte members from `t_flags` to
/// `snd_ssthresh_prev`.
#[repr(C, packed(4))]
struct XTcpcbN {
    len: u32,
    kind: u32,
    segment_queue: u64,
    duplicate_acks: i32,
    timers: [i32; 4],
    state: i32,
    rest: [u32; 41],
}

const _: () = {
    assert!(size_of::<XInpGen>() == 24);
    assert!(size_of::<XInpcbN>() == 104);
    assert!(offset_of!(XInpcbN, local) == 64);
    assert!(size_of::<XSocketN>() == 76);
    assert!(size_of::<XTcpcbN>() == 204);
};

/// The kinds of `bsd/sys/socketvar.h`, at offset 4 of every record.
const XSO_SOCKET: u32 = 0x001;
const XSO_INPCB: u32 = 0x010;
const XSO_TCPCB: u32 = 0x020;
const KIND: usize = offset_of!(XInpcbN, kind);
/// `INP_IPV6` of `inp_vflag`, `bsd/netinet/in_pcb.h`.
const INP_IPV6: u8 = 0x2;
/// `TCPS_LISTEN` and `TCPS_ESTABLISHED`, `bsd/netinet/tcp_fsm.h`.
const TCPS_LISTEN: u32 = 1;
const TCPS_ESTABLISHED: u32 = 4;
/// The IPv4 address in an `in_addr_4in6` follows three padding words.
const IPV4_IN_4IN6: usize = 12;

/// The listening sockets of one `pcblist_n` buffer of `protocol`, each TCP one
/// with its connections. A record longer than the rest of the buffer, or
/// shorter than its layout, ends the walk.
pub fn pcblist_n(buffer: &[u8], protocol: Protocol) -> Listeners {
    let mut listeners = Listeners::default();
    let Some(header) = record(buffer, 0).filter(|header| header.len() >= size_of::<XInpGen>())
    else {
        listeners.cut = Some(Why::ShortRecord);
        return listeners;
    };
    let mut at = padded(header.len());
    let mut socket = Socket::default();
    let mut ends: Vec<End> = Vec::new();
    while at < buffer.len() {
        let Some(record) = record(buffer, at) else {
            listeners.cut = Some(Why::ShortRecord);
            break;
        };
        if closes(buffer, at, record) {
            break;
        }
        match socket.add(record, protocol) {
            Ok(Some(Found::Listener(listener))) => listeners.rows.push(listener),
            Ok(Some(Found::Connection(end))) => ends.push(end),
            Ok(None) => {}
            Err(why) => {
                listeners.cut = Some(why);
                break;
            }
        }
        at += padded(record.len());
    }
    count_connections(&mut listeners.rows, &ends);
    listeners
}

/// The record at `at`, as long as its length says; `None` when the buffer
/// ends first, or when the record cannot hold its kind.
fn record(buffer: &[u8], at: usize) -> Option<&[u8]> {
    let len = usize::try_from(u32_at(buffer, at)?).ok()?;
    let end = at.checked_add(len).filter(|_| len > KIND)?;
    buffer.get(at..end)
}

/// Whether `record` is the `xinpgen` that ends the buffer.
fn closes(buffer: &[u8], at: usize, record: &[u8]) -> bool {
    record.len() == size_of::<XInpGen>() && at + record.len() == buffer.len()
}

/// Each record starts at an 8-byte boundary (`ROUNDUP64`).
fn padded(len: usize) -> usize {
    len.next_multiple_of(8)
}

/// The facts of one socket, gathered from its records.
#[derive(Debug, Default)]
struct Socket {
    local: Option<End>,
    /// Whether it has no peer.
    open: bool,
    owner: Option<(u32, u32)>,
}

/// What a socket of the buffer is, when it is one to show or to count.
enum Found {
    Listener(Listener),
    Connection(End),
}

impl Socket {
    /// Reads one record; the `xtcpcb_n` that ends a TCP socket says what it is,
    /// and the `xsocket_n` of a UDP one, which has no `xtcpcb_n`.
    fn add(&mut self, record: &[u8], protocol: Protocol) -> Result<Option<Found>, Why> {
        match u32_at(record, KIND).ok_or(Why::ShortRecord)? {
            XSO_INPCB => {
                let record = fits::<XInpcbN>(record)?;
                *self = Self {
                    local: Some(local(record).ok_or(Why::ShortRecord)?),
                    open: u16_at(record, offset_of!(XInpcbN, foreign_port)) == Some(0),
                    owner: None,
                };
            }
            XSO_SOCKET => {
                self.owner = Some(owner(fits::<XSocketN>(record)?).ok_or(Why::ShortRecord)?);
                if protocol == Protocol::Udp {
                    let socket = std::mem::take(self);
                    let listens = socket.open && socket.local.is_some_and(|(_, port)| port != 0);
                    let row = socket.listener(protocol).filter(|_| listens);
                    return Ok(row.map(Found::Listener));
                }
            }
            XSO_TCPCB => {
                let state = u32_at(fits::<XTcpcbN>(record)?, offset_of!(XTcpcbN, state));
                let socket = std::mem::take(self);
                return Ok(match state {
                    Some(TCPS_LISTEN) => socket.listener(protocol).map(Found::Listener),
                    Some(TCPS_ESTABLISHED) => socket.local.map(Found::Connection),
                    _ => None,
                });
            }
            _ => {}
        }
        Ok(None)
    }

    fn listener(self, protocol: Protocol) -> Option<Listener> {
        let (address, port) = self.local?;
        let (pid, uid) = self.owner?;
        Some(Listener {
            port,
            protocol,
            address,
            reach: Reach::of(address),
            pid: Ok(pid),
            uid: Ok(uid),
            service: Err(Why::NotOnThisSystem),
            unit: Err(Why::NotOnThisSystem),
            connections: Err(Why::NoConnections),
        })
    }
}

/// `record` when it holds every member of `T`.
fn fits<T>(record: &[u8]) -> Result<&[u8], Why> {
    Some(record)
        .filter(|record| record.len() >= size_of::<T>())
        .ok_or(Why::ShortRecord)
}

/// The local address and port of an `xinpcb_n`; the port is in network order.
fn local(record: &[u8]) -> Option<End> {
    let port = u16::from_be(u16_at(record, offset_of!(XInpcbN, local_port))?);
    let at = offset_of!(XInpcbN, local);
    let address = if record.get(offset_of!(XInpcbN, vflag))? & INP_IPV6 != 0 {
        IpAddr::V6(Ipv6Addr::from(*record.get(at..)?.first_chunk::<16>()?))
    } else {
        IpAddr::V4(Ipv4Addr::from(
            *record.get(at + IPV4_IN_4IN6..)?.first_chunk::<4>()?,
        ))
    };
    Some((address, port))
}

/// The PID and the uid of an `xsocket_n`. `so_last_pid` is the process that
/// last used the socket: launchd (pid 1) for a socket of an on-demand job.
fn owner(record: &[u8]) -> Option<(u32, u32)> {
    let pid = u32_at(record, offset_of!(XSocketN, last_pid))?;
    Some((pid, u32_at(record, offset_of!(XSocketN, uid))?))
}

/// The listening sockets of this machine now.
#[cfg(target_os = "macos")]
pub(super) fn read() -> Listeners {
    let mut all = Listeners::default();
    for (name, protocol) in [
        (c"net.inet.tcp.pcblist_n", Protocol::Tcp),
        (c"net.inet.udp.pcblist_n", Protocol::Udp),
    ] {
        let read = native::pcblist_n(name).map(|buffer| pcblist_n(&buffer, protocol));
        match read {
            Ok(listeners) => {
                all.rows.extend(listeners.rows);
                all.cut = all.cut.or(listeners.cut);
            }
            Err(why) => all.cut = Some(why),
        }
    }
    all
}

/// The sockets of a system that is not Windows, Linux or macOS.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub(super) fn read() -> Listeners {
    Listeners {
        rows: Vec::new(),
        cut: Some(Why::NotReadYet),
    }
}

#[cfg(target_os = "macos")]
mod native {
    use std::ffi::CStr;
    use std::io;

    use super::Why;

    /// Sockets opened between the size and the read can outgrow the room
    /// left; the read is asked again this many times.
    const ATTEMPTS: usize = 3;

    /// The buffer of the list `name`.
    pub(super) fn pcblist_n(name: &CStr) -> Result<Vec<u8>, Why> {
        let mut buffer = Vec::new();
        for _ in 0..ATTEMPTS {
            let size = size(name)?;
            buffer.resize(size + size / 8, 0);
            if let Some(len) = fill(name, &mut buffer)? {
                buffer.truncate(len);
                return Ok(buffer);
            }
        }
        Err(Why::Failed)
    }

    #[expect(unsafe_code, reason = "FFI: sysctlbyname")]
    fn size(name: &CStr) -> Result<usize, Why> {
        let mut size = 0usize;
        // SAFETY: `name` ends with a nul; a null buffer asks only for the size; no value is set.
        let status = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                std::ptr::null_mut(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status == 0 {
            Ok(size)
        } else {
            Err(why(&io::Error::last_os_error()))
        }
    }

    /// The length written into `buffer`; `None` when the list outgrew it.
    #[expect(unsafe_code, reason = "FFI: sysctlbyname")]
    fn fill(name: &CStr, buffer: &mut [u8]) -> Result<Option<usize>, Why> {
        let mut size = buffer.len();
        // SAFETY: `buffer` holds `size` writable bytes, the size passed; no value is set.
        let status = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                buffer.as_mut_ptr().cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status == 0 {
            return Ok(Some(size));
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOMEM) => Ok(None),
            _ => Err(why(&error)),
        }
    }

    fn why(error: &io::Error) -> Why {
        match error.raw_os_error() {
            Some(libc::ENOENT) => Why::NotOnThisSystem,
            Some(libc::EPERM | libc::EACCES) => Why::NotAllowed,
            _ => Why::Failed,
        }
    }
}

#[cfg(test)]
#[path = "macos_tests.rs"]
mod tests;
