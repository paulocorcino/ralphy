//! The tables of `GetExtendedTcpTable` with `TCP_TABLE_OWNER_MODULE_LISTENER`
//! (tcpmib.h): a row count, then one `MIB_TCPROW_OWNER_MODULE` or
//! `MIB_TCP6ROW_OWNER_MODULE` per socket. The parser is a pure function,
//! compiled everywhere; it reads no row past the end of the table.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::{Fact, Listener, Reach, Why};
use crate::parse::u32_at;

/// The address family of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    V4,
    V6,
}

/// `MIB_TCP_STATE_LISTEN`.
const LISTEN: u32 = 2;
/// The row count, padded to the 8-byte alignment of the rows.
const HEADER: usize = 8;

/// The size of a row and the offset of each fact in it.
#[derive(Debug)]
struct Layout {
    size: usize,
    state: usize,
    address: usize,
    port: usize,
    pid: usize,
}

const V4: Layout = Layout {
    size: 160,
    state: 0,
    address: 4,
    port: 8,
    pid: 20,
};

const V6: Layout = Layout {
    size: 192,
    state: 48,
    address: 0,
    port: 20,
    pid: 52,
};

impl Family {
    fn layout(self) -> &'static Layout {
        match self {
            Self::V4 => &V4,
            Self::V6 => &V6,
        }
    }
}

/// The listening sockets of one table. `service` names the owner of one row
/// from its bytes. A table shorter than its row count gives no row.
pub fn table(
    bytes: &[u8],
    family: Family,
    mut service: impl FnMut(&[u8]) -> Fact<String>,
) -> Fact<Vec<Listener>> {
    let layout = family.layout();
    let count = u32_at(bytes, 0).ok_or(Why::ShortTable)?;
    if count == 0 {
        return Ok(Vec::new());
    }
    let rows = usize::try_from(count)
        .ok()
        .and_then(|count| count.checked_mul(layout.size))
        .and_then(|size| size.checked_add(HEADER))
        .and_then(|end| bytes.get(HEADER..end))
        .ok_or(Why::ShortTable)?;
    Ok(rows
        .chunks_exact(layout.size)
        .filter(|row| u32_at(row, layout.state) == Some(LISTEN))
        .filter_map(|row| listener(row, family, &mut service))
        .collect())
}

fn listener(
    row: &[u8],
    family: Family,
    service: &mut impl FnMut(&[u8]) -> Fact<String>,
) -> Option<Listener> {
    let layout = family.layout();
    let at = row.get(layout.address..)?;
    let address = match family {
        Family::V4 => IpAddr::V4(Ipv4Addr::from(*at.first_chunk::<4>()?)),
        Family::V6 => IpAddr::V6(Ipv6Addr::from(*at.first_chunk::<16>()?)),
    };
    // The port is in network byte order in the low 16 bits of a `DWORD`.
    let port = u16::from_be_bytes(*row.get(layout.port..)?.first_chunk()?);
    Some(Listener {
        port,
        address,
        reach: Reach::of(address),
        pid: Ok(u32_at(row, layout.pid)?),
        uid: Err(Why::NotOnThisSystem),
        service: service(row),
        unit: Err(Why::NotOnThisSystem),
    })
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

    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, NO_ERROR,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetOwnerModuleFromTcp6Entry, GetOwnerModuleFromTcpEntry,
        MIB_TCP6ROW_OWNER_MODULE, MIB_TCPROW_OWNER_MODULE, TCPIP_OWNER_MODULE_INFO_BASIC,
        TCPIP_OWNER_MODULE_INFO_CLASS, TCP_TABLE_OWNER_MODULE_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    use super::{module_name, table, Family, V4, V6};
    use crate::ports::{Fact, Listeners, Why};

    const _: () = assert!(size_of::<MIB_TCPROW_OWNER_MODULE>() == V4.size);
    const _: () = assert!(size_of::<MIB_TCP6ROW_OWNER_MODULE>() == V6.size);

    /// Calls of a size and then a buffer, as a socket opened in between grows the answer.
    const TRIES: usize = 3;
    /// Room for the sockets opened between the size and the table, in bytes.
    const SPARE: u32 = 4_096;
    /// The first buffer of an owner module, in 8-byte words: two pointers and two names.
    const MODULE_WORDS: usize = 128;

    /// `GetOwnerModuleFromTcpEntry` or `GetOwnerModuleFromTcp6Entry`.
    type OwnerQuery<T> = unsafe extern "system" fn(
        *const T,
        TCPIP_OWNER_MODULE_INFO_CLASS,
        *mut c_void,
        *mut u32,
    ) -> u32;

    pub(super) fn read() -> Listeners {
        let mut listeners = Listeners::default();
        for family in [Family::V4, Family::V6] {
            let rows = fetch(family).and_then(|bytes| {
                table(&bytes, family, |row| match family {
                    Family::V4 => owner(row, GetOwnerModuleFromTcpEntry),
                    Family::V6 => owner(row, GetOwnerModuleFromTcp6Entry),
                })
            });
            match rows {
                Ok(rows) => listeners.rows.extend(rows),
                Err(why) => listeners.cut = Some(why),
            }
        }
        listeners
    }

    /// The bytes of the table of one family.
    #[expect(unsafe_code, reason = "FFI: GetExtendedTcpTable")]
    fn fetch(family: Family) -> Fact<Vec<u8>> {
        let af = u32::from(match family {
            Family::V4 => AF_INET,
            Family::V6 => AF_INET6,
        });
        let mut size = 0u32;
        for _ in 0..TRIES {
            let mut words = vec![0u64; usize::try_from(size.div_ceil(8)).or(Err(Why::Failed))?];
            let mut room = size;
            // SAFETY: `words` holds `room` writable bytes, 8-byte aligned; a 0 size asks
            // only for the size.
            let status = unsafe {
                GetExtendedTcpTable(
                    words.as_mut_ptr().cast(),
                    &raw mut room,
                    0,
                    af,
                    TCP_TABLE_OWNER_MODULE_LISTENER,
                    0,
                )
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
