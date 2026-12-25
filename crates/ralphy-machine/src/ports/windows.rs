//! The tables of `GetExtendedTcpTable` with `TCP_TABLE_OWNER_MODULE_ALL`
//! (tcpmib.h) and of `GetExtendedUdpTable` with `UDP_TABLE_OWNER_MODULE`
//! (udpmib.h): a row count, then one row per socket. The parser is a pure
//! function, compiled everywhere; it reads no row past the end of the table.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::join::End;
use super::{Fact, Listener, Protocol, Reach, Why};
use crate::parse::u32_at;

/// The address family of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    V4,
    V6,
}

/// `MIB_TCP_STATE_LISTEN` and `MIB_TCP_STATE_ESTAB`.
const LISTEN: u32 = 2;
const ESTABLISHED: u32 = 5;
/// The row count, padded to the 8-byte alignment of the rows.
const HEADER: usize = 8;

/// The size of a row and the offset of each fact in it.
#[derive(Debug)]
struct Layout {
    size: usize,
    /// `None` for UDP, which has no state.
    state: Option<usize>,
    address: usize,
    port: usize,
    pid: usize,
}

const V4: Layout = Layout {
    size: 160,
    state: Some(0),
    address: 4,
    port: 8,
    pid: 20,
};

const V6: Layout = Layout {
    size: 192,
    state: Some(48),
    address: 0,
    port: 20,
    pid: 52,
};

const UDP4: Layout = Layout {
    size: 160,
    state: None,
    address: 0,
    port: 4,
    pid: 8,
};

const UDP6: Layout = Layout {
    size: 176,
    state: None,
    address: 0,
    port: 20,
    pid: 24,
};

fn layout(protocol: Protocol, family: Family) -> &'static Layout {
    match (protocol, family) {
        (Protocol::Tcp, Family::V4) => &V4,
        (Protocol::Tcp, Family::V6) => &V6,
        (Protocol::Udp, Family::V4) => &UDP4,
        (Protocol::Udp, Family::V6) => &UDP6,
    }
}

/// The sockets of one table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sockets {
    pub listeners: Vec<Listener>,
    /// This machine's end of each open TCP connection.
    pub ends: Vec<End>,
}

/// The sockets of one table. `service` names the owner of the row of one
/// listener from its bytes. A table shorter than its row count gives no row.
pub fn table(
    bytes: &[u8],
    protocol: Protocol,
    family: Family,
    mut service: impl FnMut(&[u8]) -> Fact<String>,
) -> Fact<Sockets> {
    let layout = layout(protocol, family);
    let count = u32_at(bytes, 0).ok_or(Why::ShortTable)?;
    let mut sockets = Sockets::default();
    if count == 0 {
        return Ok(sockets);
    }
    let rows = usize::try_from(count)
        .ok()
        .and_then(|count| count.checked_mul(layout.size))
        .and_then(|size| size.checked_add(HEADER))
        .and_then(|end| bytes.get(HEADER..end))
        .ok_or(Why::ShortTable)?;
    for row in rows.chunks_exact(layout.size) {
        let state = layout.state.map_or(Some(LISTEN), |at| u32_at(row, at));
        let Some((address, port)) = end(row, layout, family) else {
            continue;
        };
        match state {
            Some(LISTEN) => sockets.listeners.push(Listener {
                port,
                protocol,
                address,
                reach: Reach::of(address),
                pid: u32_at(row, layout.pid).ok_or(Why::ShortTable),
                uid: Err(Why::NotOnThisSystem),
                service: service(row),
                unit: Err(Why::NotOnThisSystem),
                connections: Err(Why::NoConnections),
            }),
            Some(ESTABLISHED) => sockets.ends.push((address, port)),
            _ => {}
        }
    }
    Ok(sockets)
}

/// The local address and port of a row.
fn end(row: &[u8], layout: &Layout, family: Family) -> Option<End> {
    let at = row.get(layout.address..)?;
    let address = match family {
        Family::V4 => IpAddr::V4(Ipv4Addr::from(*at.first_chunk::<4>()?)),
        Family::V6 => IpAddr::V6(Ipv6Addr::from(*at.first_chunk::<16>()?)),
    };
    // The port is in network byte order in the low 16 bits of a `DWORD`.
    let port = u16::from_be_bytes(*row.get(layout.port..)?.first_chunk()?);
    Some((address, port))
}

/// The name a `TCPIP_OWNER_MODULE_BASIC_INFO` at the start of `buffer` points
/// to, when the pointer is inside `buffer`; `buffer` was at address `base`.
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "only Windows reads an owner module")
)]
fn module_name(buffer: &[u8], base: usize) -> Fact<String> {
    let pointer = usize::from_ne_bytes(*buffer.first_chunk().ok_or(Why::Failed)?);
    let offset = pointer.checked_sub(base).ok_or(Why::Failed)?;
    let units: Vec<u16> = buffer
        .get(offset..)
        .ok_or(Why::Failed)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_ne_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    // A protected process gives an empty name to a normal user.
    (!units.is_empty())
        .then(|| String::from_utf16_lossy(&units))
        .ok_or(Why::NotAllowed)
}

/// The listening sockets of this machine now.
#[cfg(windows)]
pub(super) fn read() -> super::Listeners {
    native::read()
}

#[cfg(windows)]
mod native {
    use std::ffi::c_void;
    use std::mem::offset_of;

    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, NO_ERROR,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetExtendedUdpTable, GetOwnerModuleFromTcp6Entry,
        GetOwnerModuleFromTcpEntry, GetOwnerModuleFromUdp6Entry, GetOwnerModuleFromUdpEntry,
        MIB_TCP6ROW_OWNER_MODULE, MIB_TCPROW_OWNER_MODULE, MIB_UDP6ROW_OWNER_MODULE,
        MIB_UDPROW_OWNER_MODULE, TCPIP_OWNER_MODULE_INFO_BASIC, TCPIP_OWNER_MODULE_INFO_CLASS,
        TCP_TABLE_OWNER_MODULE_ALL, UDP_TABLE_OWNER_MODULE,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    use super::{module_name, table, Family, UDP4, UDP6, V4, V6};
    use crate::ports::join::count_connections;
    use crate::ports::{Fact, Listeners, Protocol, Why};

    const _: () = assert!(size_of::<MIB_TCPROW_OWNER_MODULE>() == V4.size);
    const _: () = assert!(size_of::<MIB_TCP6ROW_OWNER_MODULE>() == V6.size);
    const _: () = assert!(size_of::<MIB_UDPROW_OWNER_MODULE>() == UDP4.size);
    const _: () = assert!(offset_of!(MIB_UDPROW_OWNER_MODULE, dwOwningPid) == UDP4.pid);
    const _: () = assert!(size_of::<MIB_UDP6ROW_OWNER_MODULE>() == UDP6.size);
    const _: () = assert!(offset_of!(MIB_UDP6ROW_OWNER_MODULE, dwLocalPort) == UDP6.port);
    const _: () = assert!(offset_of!(MIB_UDP6ROW_OWNER_MODULE, dwOwningPid) == UDP6.pid);

    /// Calls of a size and then a buffer, as a socket opened in between grows the answer.
    const TRIES: usize = 3;
    /// Room for the sockets opened between the size and the table, in bytes.
    const SPARE: u32 = 4_096;
    /// The first buffer of an owner module, in 8-byte words: two pointers and two names.
    const MODULE_WORDS: usize = 128;

    /// `GetOwnerModuleFromTcpEntry`, or its function of another table.
    type OwnerQuery<T> = unsafe extern "system" fn(
        *const T,
        TCPIP_OWNER_MODULE_INFO_CLASS,
        *mut c_void,
        *mut u32,
    ) -> u32;

    pub(super) fn read() -> Listeners {
        let mut listeners = Listeners::default();
        let mut ends = Vec::new();
        for (protocol, family) in [
            (Protocol::Tcp, Family::V4),
            (Protocol::Tcp, Family::V6),
            (Protocol::Udp, Family::V4),
            (Protocol::Udp, Family::V6),
        ] {
            let sockets = fetch(protocol, family).and_then(|bytes| {
                table(&bytes, protocol, family, |row| {
                    owner_of(row, protocol, family)
                })
            });
            match sockets {
                Ok(sockets) => {
                    listeners.rows.extend(sockets.listeners);
                    ends.extend(sockets.ends);
                }
                Err(why) => listeners.cut = Some(why),
            }
        }
        count_connections(&mut listeners.rows, &ends);
        listeners
    }

    fn owner_of(row: &[u8], protocol: Protocol, family: Family) -> Fact<String> {
        match (protocol, family) {
            (Protocol::Tcp, Family::V4) => owner(row, GetOwnerModuleFromTcpEntry),
            (Protocol::Tcp, Family::V6) => owner(row, GetOwnerModuleFromTcp6Entry),
            (Protocol::Udp, Family::V4) => owner(row, GetOwnerModuleFromUdpEntry),
            (Protocol::Udp, Family::V6) => owner(row, GetOwnerModuleFromUdp6Entry),
        }
    }

    /// The bytes of the table of one protocol and family.
    #[expect(unsafe_code, reason = "FFI: GetExtendedTcpTable, GetExtendedUdpTable")]
    fn fetch(protocol: Protocol, family: Family) -> Fact<Vec<u8>> {
        let af = u32::from(match family {
            Family::V4 => AF_INET,
            Family::V6 => AF_INET6,
        });
        let mut size = 0u32;
        for _ in 0..TRIES {
            let mut words = vec![0u64; usize::try_from(size.div_ceil(8)).or(Err(Why::Failed))?];
            let mut room = size;
            let buffer = words.as_mut_ptr().cast();
            // SAFETY: `words` holds `room` writable bytes, 8-byte aligned; a 0 size asks
            // only for the size.
            let status = unsafe {
                match protocol {
                    Protocol::Tcp => GetExtendedTcpTable(
                        buffer,
                        &raw mut room,
                        0,
                        af,
                        TCP_TABLE_OWNER_MODULE_ALL,
                        0,
                    ),
                    Protocol::Udp => {
                        GetExtendedUdpTable(buffer, &raw mut room, 0, af, UDP_TABLE_OWNER_MODULE, 0)
                    }
                }
            };
            match status {
                NO_ERROR => return Ok(words.iter().flat_map(|word| word.to_ne_bytes()).collect()),
                ERROR_INSUFFICIENT_BUFFER => size = room.saturating_add(SPARE),
                _ => return Err(Why::Failed),
            }
        }
        Err(Why::Failed)
    }

    /// The owner module of one row of a table.
    #[expect(unsafe_code, reason = "FFI: the owner module of a table row")]
    fn owner<T: Copy>(row: &[u8], query: OwnerQuery<T>) -> Fact<String> {
        let row = row.get(..size_of::<T>()).ok_or(Why::Failed)?;
        // SAFETY: `T` is a row of the table, a C struct of integers that any bytes
        // make valid, and `row` holds its bytes; the read needs no alignment.
        let entry = unsafe { row.as_ptr().cast::<T>().read_unaligned() };
        let mut words = vec![0u64; MODULE_WORDS];
        for _ in 0..TRIES {
            let mut size = u32::try_from(words.len() * 8).or(Err(Why::Failed))?;
            // SAFETY: `entry` is a row of the table, and `words` holds `size` writable bytes.
            let status = unsafe {
                query(
                    &raw const entry,
                    TCPIP_OWNER_MODULE_INFO_BASIC,
                    words.as_mut_ptr().cast(),
                    &raw mut size,
                )
            };
            match status {
                NO_ERROR => {
                    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
                    return module_name(&bytes, words.as_ptr().addr());
                }
                ERROR_INSUFFICIENT_BUFFER => {
                    words.resize(usize::try_from(size.div_ceil(8)).or(Err(Why::Failed))?, 0);
                }
                ERROR_ACCESS_DENIED => return Err(Why::NotAllowed),
                _ => return Err(Why::Failed),
            }
        }
        Err(Why::Failed)
    }
}
