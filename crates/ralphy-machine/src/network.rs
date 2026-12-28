//! The send and receive speed of each network interface, from two readings
//! of its cumulative byte counters (ADR-0107 D5). The parser and the filter
//! of each system are pure functions, compiled everywhere; only the native
//! read is behind `#[cfg]`.

use std::time::{Duration, Instant};

use crate::{per_second, with_previous, Known};

mod facts;

pub use facts::{InterfaceFacts, Ipv4};

/// The cumulative bytes of one interface at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceCounters {
    pub name: String,
    pub received: u64,
    pub sent: u64,
}

/// One interface between two readings, in bytes per second. `None` is a
/// speed that cannot be known: the first reading, or a counter that went back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub name: String,
    pub received_per_second: Option<u64>,
    pub sent_per_second: Option<u64>,
    /// `None` when the system does not list it, or before [`Network::read`] adds it.
    pub facts: Option<InterfaceFacts>,
}

/// The speed of each interface of `later`, against the interface of the
/// same name in `earlier`, read `elapsed` before.
pub fn between(
    earlier: &[InterfaceCounters],
    later: &[InterfaceCounters],
    elapsed: Duration,
) -> Vec<Interface> {
    with_previous(earlier, later, |counters| &counters.name)
        .map(|(before, now)| Interface {
            name: now.name.clone(),
            received_per_second: before
                .and_then(|before| per_second(before.received, now.received, elapsed)),
            sent_per_second: before.and_then(|before| per_second(before.sent, now.sent, elapsed)),
            facts: None,
        })
        .collect()
}

/// Reads the interfaces of this machine and keeps the previous counters, so
/// a reading after the first has the speed of the time between the two.
#[derive(Debug, Default)]
pub struct Network {
    previous: Option<(Instant, Vec<InterfaceCounters>)>,
    facts: facts::Kept,
    native: native::State,
}

impl Network {
    pub fn new() -> Self {
        Self::default()
    }

    /// The interfaces now. A failed read keeps the previous counters, so the
    /// next speed spans the time since the last good one.
    pub fn read(&mut self) -> Known<Vec<Interface>> {
        let counters = native::read(&mut self.native)?;
        let now = Instant::now();
        let mut interfaces = match &self.previous {
            Some((at, earlier)) => between(earlier, &counters, now.duration_since(*at)),
            None => between(&[], &counters, Duration::ZERO),
        };
        for interface in &mut interfaces {
            interface.facts = self.facts.of(&interface.name, now);
        }
        self.previous = Some((now, counters));
        Ok(interfaces)
    }
}

/// `/proc/net/dev` (proc(5)).
pub mod linux {
    use super::InterfaceCounters;

    /// The interfaces of `/proc/net/dev`, without the loopback `lo`.
    pub fn net_dev(text: &str) -> Vec<InterfaceCounters> {
        text.lines().filter_map(interface).collect()
    }

    /// `name: rx_bytes rx_packets ... (8 receive fields) tx_bytes ...`.
    fn interface(line: &str) -> Option<InterfaceCounters> {
        let (name, fields) = line.split_once(':')?;
        let name = name.trim();
        if name == "lo" {
            return None;
        }
        let mut fields = fields.split_whitespace();
        let received = fields.next()?.parse().ok()?;
        let sent = fields.nth(7)?.parse().ok()?;
        Some(InterfaceCounters {
            name: name.to_owned(),
            received,
            sent,
        })
    }
}

/// The rows of `GetIfTable2` (`MIB_IF_ROW2`, netioapi.h).
pub mod windows {
    /// `HardwareInterface` of `InterfaceAndOperStatusFlags`.
    pub const HARDWARE: u8 = 0x01;
    /// `FilterInterface` of `InterfaceAndOperStatusFlags`.
    pub const FILTER: u8 = 0x02;
    /// `IF_TYPE_SOFTWARE_LOOPBACK` (ipifcons.h).
    pub const SOFTWARE_LOOPBACK: u32 = 24;
    /// `IF_TYPE_TUNNEL` (ipifcons.h).
    pub const TUNNEL: u32 = 131;

    /// Whether a row is an interface of the hardware: a filter driver's
    /// row, a virtual switch, the loopback and a tunnel are left out.
    pub fn keeps(kind: u32, flags: u8) -> bool {
        let hardware = flags & HARDWARE != 0 && flags & FILTER == 0;
        hardware && kind != SOFTWARE_LOOPBACK && kind != TUNNEL
    }
}

/// The `NET_RT_IFLIST2` records of `sysctl` on macOS: an `if_msghdr2`
/// (`net/if.h`) per interface, followed by its `sockaddr_dl` (`net/if_dl.h`).
/// Each record is read with a check of its length.
pub mod macos {
    use super::InterfaceCounters;
    use crate::parse::{u16_at, u32_at, u64_at};

    const RTM_IFINFO2: u8 = 0x12;
    const IFF_LOOPBACK: u32 = 0x8;
    const AF_LINK: u8 = 18;
    /// Offsets in `if_msghdr2`; `ifm_data` is an `if_data64` (`net/if_var.h`).
    const TYPE: usize = 3;
    const FLAGS: usize = 8;
    const INDEX: usize = 12;
    const RECEIVED: usize = 32 + 64;
    const SENT: usize = 32 + 72;
    const HEADER: usize = 32 + 128;
    /// Offsets in the `sockaddr_dl` right after the header.
    const LINK_FAMILY: usize = HEADER + 1;
    const LINK_NAME_LENGTH: usize = HEADER + 5;
    const LINK_NAME: usize = HEADER + 8;

    /// The interfaces of one `NET_RT_IFLIST2` buffer, without the loopback.
    /// A record shorter than its header, or longer than the buffer, ends the parse.
    pub fn iflist2(buffer: &[u8]) -> Vec<InterfaceCounters> {
        let mut interfaces = Vec::new();
        let mut rest = buffer;
        while let Some(length) = u16_at(rest, 0).map(usize::from) {
            let Some(record) = rest.get(..length).filter(|_| length > TYPE) else {
                break;
            };
            if record.get(TYPE) == Some(&RTM_IFINFO2) {
                if length < HEADER {
                    break;
                }
                interfaces.extend(interface(record));
            }
            rest = rest.get(length..).unwrap_or_default();
        }
        interfaces
    }

    fn interface(record: &[u8]) -> Option<InterfaceCounters> {
        if u32_at(record, FLAGS)? & IFF_LOOPBACK != 0 {
            return None;
        }
        Some(InterfaceCounters {
            name: link_name(record).unwrap_or(format!("if{}", u16_at(record, INDEX)?)),
            received: u64_at(record, RECEIVED)?,
            sent: u64_at(record, SENT)?,
        })
    }

    /// The interface name held in the `sockaddr_dl`, such as `en0`.
    fn link_name(record: &[u8]) -> Option<String> {
        if *record.get(LINK_FAMILY)? != AF_LINK {
            return None;
        }
        let length = usize::from(*record.get(LINK_NAME_LENGTH)?);
        let name = record.get(LINK_NAME..LINK_NAME + length)?;
        Some(String::from_utf8_lossy(name).into_owned()).filter(|name| !name.is_empty())
    }
}

#[cfg(windows)]
mod native {
    use windows_sys::Win32::Foundation::NO_ERROR;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfEntry2, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
    };

    use super::{windows, InterfaceCounters};
    use crate::{Known, Unknown};

    /// The list of interfaces is read again after this many readings, so an
    /// interface added since then shows.
    const LIST_EVERY: u32 = 60;

    /// The kept interfaces of the last `GetIfTable2`; each reading asks
    /// `GetIfEntry2` for those only.
    #[derive(Debug, Default)]
    pub(super) struct State {
        kept: Vec<(u32, String)>,
        readings: u32,
    }

    pub(super) fn read(state: &mut State) -> Known<Vec<InterfaceCounters>> {
        if state.readings == 0 || state.readings >= LIST_EVERY {
            state.kept = list()?;
            state.readings = 0;
        }
        state.readings += 1;
        let mut counters = Vec::with_capacity(state.kept.len());
        for (index, name) in &state.kept {
            match entry(*index) {
                Some((received, sent)) => counters.push(InterfaceCounters {
                    name: name.clone(),
                    received,
                    sent,
                }),
                // A removed interface: the next reading lists them again.
                None => state.readings = LIST_EVERY,
            }
        }
        Ok(counters)
    }

    /// The index and the alias of each interface the filter keeps.
    #[expect(unsafe_code, reason = "FFI: GetIfTable2 and FreeMibTable")]
    fn list() -> Known<Vec<(u32, String)>> {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: `table` is a valid out pointer; the call allocates the table.
        if unsafe { GetIfTable2(&raw mut table) } != NO_ERROR || table.is_null() {
            return Err(Unknown::Failed);
        }
        // SAFETY: on success `table` points to a table of `NumEntries` rows
        // that stays valid until the `FreeMibTable` below.
        let rows = unsafe {
            let count = usize::try_from((*table).NumEntries).unwrap_or(0);
            std::slice::from_raw_parts((&raw const (*table).Table).cast::<MIB_IF_ROW2>(), count)
        };
        let kept = rows
            .iter()
            .filter(|row| windows::keeps(row.Type, row.InterfaceAndOperStatusFlags._bitfield))
            .map(|row| (row.InterfaceIndex, alias(&row.Alias)))
            .collect();
        // SAFETY: `table` came from `GetIfTable2` and is freed once; `rows` is not used after.
        unsafe { FreeMibTable(table.cast()) };
        Ok(kept)
    }

    /// The bytes received and sent by the interface of this index.
    #[expect(unsafe_code, reason = "FFI: GetIfEntry2")]
    fn entry(index: u32) -> Option<(u64, u64)> {
        let mut row = MIB_IF_ROW2 {
            InterfaceIndex: index,
            ..MIB_IF_ROW2::default()
        };
        // SAFETY: `row` is a valid, writable MIB_IF_ROW2 whose index names the interface.
        let status = unsafe { GetIfEntry2(&raw mut row) };
        (status == NO_ERROR).then_some((row.InOctets, row.OutOctets))
    }

    fn alias(wide: &[u16]) -> String {
        let end = wide
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(wide.len());
        String::from_utf16_lossy(wide.get(..end).unwrap_or_default())
    }
}

#[cfg(target_os = "linux")]
mod native {
    use std::io::Read;

    use super::{linux, InterfaceCounters};
    use crate::{Known, Unknown};

    /// The text of the last read, kept so a reading does not allocate it again.
    #[derive(Debug, Default)]
    pub(super) struct State {
        text: String,
    }

    pub(super) fn read(state: &mut State) -> Known<Vec<InterfaceCounters>> {
        state.text.clear();
        std::fs::File::open("/proc/net/dev")
            .and_then(|mut file| file.read_to_string(&mut state.text))
            .or(Err(Unknown::Failed))?;
        Ok(linux::net_dev(&state.text))
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::{macos, InterfaceCounters};
    use crate::{Known, Unknown};

    /// Room for interfaces added between the size and the list.
    const SPARE: usize = 1_024;

    /// The buffer of the last read, kept so a reading does not allocate it again.
    #[derive(Debug, Default)]
    pub(super) struct State {
        buffer: Vec<u8>,
    }

    #[expect(unsafe_code, reason = "FFI: sysctl")]
    pub(super) fn read(state: &mut State) -> Known<Vec<InterfaceCounters>> {
        let mut name = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
        let mut size = 0usize;
        // SAFETY: `name` holds the six integers passed; a null buffer asks only for the size.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                6,
                std::ptr::null_mut(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return Err(Unknown::Failed);
        }
        state.buffer.resize(size + SPARE, 0);
        let mut size = state.buffer.len();
        // SAFETY: `buffer` holds `size` writable bytes, the size passed; no new value is set.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                6,
                state.buffer.as_mut_ptr().cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return Err(Unknown::Failed);
        }
        Ok(macos::iflist2(state.buffer.get(..size).unwrap_or_default()))
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod native {
    use super::InterfaceCounters;
    use crate::{Known, Unknown};

    #[derive(Debug, Default)]
    pub(super) struct State;

    pub(super) fn read(_state: &mut State) -> Known<Vec<InterfaceCounters>> {
        Err(Unknown::NotSupported)
    }
}

#[cfg(test)]
mod tests;
