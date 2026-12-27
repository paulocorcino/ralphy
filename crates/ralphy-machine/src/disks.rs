//! The busy share and the read and write speed of each disk, from two
//! readings of its cumulative counters (ADR-0107 D5). The parser of each
//! system is a pure function, compiled everywhere; only the native read is
//! behind `#[cfg]`, and it runs off the caller's thread with a time limit.

use std::time::{Duration, Instant};

use crate::timed::{Timed, TIME_LIMIT};
use crate::{per_second, with_previous, Known, Unknown};

/// The time a disk was busy, as each system counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusyTime {
    /// Milliseconds with I/O in flight since start (Linux), against the wall clock.
    InFlightMs(u64),
    /// The idle time and the time of the query, in one unit (Windows, 100 ns).
    Idle { idle: u64, query: u64 },
    /// The system gives no busy time (macOS).
    NotGiven,
}

/// The cumulative counters of one disk at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskCounters {
    pub name: String,
    /// The product name of the device, when the system gives it.
    pub model: Option<String>,
    /// In bytes, when the system gives it.
    pub size: Option<u64>,
    pub read_bytes: u64,
    pub written_bytes: u64,
    pub busy: BusyTime,
}

/// One disk between two readings. A `None` speed or busy share cannot be
/// known: the first reading, or a counter that went back.
#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    pub name: String,
    pub model: Option<String>,
    /// In bytes, when the system gives it.
    pub size: Option<u64>,
    /// The busy share in percent, at most 100; `NotSupported` where the
    /// system gives no busy time.
    pub busy: Known<Option<f64>>,
    pub read_per_second: Option<u64>,
    pub written_per_second: Option<u64>,
}

/// Each disk of `later`, against the disk of the same name in `earlier`,
/// read `elapsed` before.
pub fn between(earlier: &[DiskCounters], later: &[DiskCounters], elapsed: Duration) -> Vec<Disk> {
    with_previous(earlier, later, |counters| &counters.name)
        .map(|(before, now)| Disk {
            name: now.name.clone(),
            model: now.model.clone(),
            size: now.size,
            busy: busy_share(before.map(|before| before.busy), now.busy, elapsed),
            read_per_second: before
                .and_then(|before| per_second(before.read_bytes, now.read_bytes, elapsed)),
            written_per_second: before
                .and_then(|before| per_second(before.written_bytes, now.written_bytes, elapsed)),
        })
        .collect()
}

fn busy_share(before: Option<BusyTime>, now: BusyTime, elapsed: Duration) -> Known<Option<f64>> {
    match now {
        BusyTime::NotGiven => Err(Unknown::NotSupported),
        BusyTime::InFlightMs(later) => Ok(if let Some(BusyTime::InFlightMs(earlier)) = before {
            let wall = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
            percent(later.checked_sub(earlier), wall)
        } else {
            None
        }),
        BusyTime::Idle { idle, query } => Ok(
            if let Some(BusyTime::Idle {
                idle: was_idle,
                query: was,
            }) = before
            {
                let span = query.checked_sub(was);
                let idle = idle.checked_sub(was_idle);
                span.zip(idle)
                    .and_then(|(span, idle)| percent(span.checked_sub(idle.min(span)), span))
            } else {
                None
            },
        ),
    }
}

/// `part` of `whole` in percent with two decimals, at most 100.
fn percent(part: Option<u64>, whole: u64) -> Option<f64> {
    let part = part?.min(whole);
    let hundredths = u128::from(part) * 10_000 / u128::from(whole).max(1);
    let hundredths = u32::try_from(hundredths).ok().filter(|_| whole > 0)?;
    Some(f64::from(hundredths) / 100.0)
}

/// Reads the disks of this machine and keeps the previous counters, so a
/// reading after the first has the speeds of the time between the two.
#[derive(Debug)]
pub struct Disks {
    previous: Option<(Instant, Vec<DiskCounters>)>,
    native: Option<native::State>,
    timed: Timed,
}

impl Default for Disks {
    fn default() -> Self {
        Self {
            previous: None,
            native: None,
            timed: Timed::new(TIME_LIMIT),
        }
    }
}

impl Disks {
    pub fn new() -> Self {
        Self::default()
    }

    /// The disks now. A read past the time limit is `TimedOut`; a failed read
    /// keeps the previous counters, so the next speed spans the time since
    /// the last good one.
    pub fn read(&mut self) -> Known<Vec<Disk>> {
        let mut state = self.native.take().unwrap_or_default();
        let (state, at, counters) = self.timed.read(move || {
            let counters = native::read(&mut state);
            Ok((state, Instant::now(), counters))
        })?;
        self.native = Some(state);
        let mut counters = counters?;
        // A card reader with no card.
        counters.retain(|disk| disk.size != Some(0));
        let disks = match &self.previous {
            Some((was, earlier)) => between(earlier, &counters, at.duration_since(*was)),
            None => between(&[], &counters, Duration::ZERO),
        };
        self.previous = Some((at, counters));
        Ok(disks)
    }
}

/// The names of the disks a volume is on, as [`Disk::name`] gives them; empty
/// when the system does not say. `volume` is the drive on Windows (`C:`), the
/// device number on Linux (`8:2`), or its path for a file system with no device
/// of its own (Btrfs), and the device on macOS (`/dev/disk1s1`).
pub(crate) fn of_volume(volume: &str) -> Vec<String> {
    native::of_volume(volume)
}

/// `/proc/diskstats` (the kernel's Documentation/admin-guide/iostats.rst).
pub mod linux {
    use super::{BusyTime, DiskCounters};

    /// The unit of the sector fields, whatever the disk's own sector size.
    const SECTOR: u64 = 512;
    /// Devices that are not a disk of the machine: memory, files, device
    /// mapper and RAID layers over a disk already listed, optical and floppy.
    const NOT_A_DISK: [&str; 8] = ["ram", "loop", "zram", "dm-", "md", "sr", "fd", "nbd"];

    /// Whether `/proc/sys/kernel/osrelease` is the kernel of WSL.
    pub fn is_wsl(osrelease: &str) -> bool {
        osrelease.to_ascii_lowercase().contains("microsoft")
    }

    /// The disks this machine shows. WSL gives each distribution the disks of
    /// every other one, of Docker Desktop and of its own system: there, only a
    /// disk that holds a volume of this distribution stays, when one does.
    pub fn shown(disks: Vec<DiskCounters>, wsl: bool, own: &[String]) -> Vec<DiskCounters> {
        if !wsl || own.is_empty() {
            return disks;
        }
        let mine = |disk: &DiskCounters| own.contains(&disk.name);
        disks.into_iter().filter(mine).collect()
    }

    /// The whole disks of `/proc/diskstats`: no partition, no virtual device.
    pub fn diskstats(text: &str) -> Vec<DiskCounters> {
        let all: Vec<DiskCounters> = text.lines().filter_map(disk).collect();
        let names: Vec<&str> = all.iter().map(|disk| disk.name.as_str()).collect();
        let partitions: Vec<bool> = names
            .iter()
            .map(|name| names.iter().any(|whole| is_partition_of(name, whole)))
            .collect();
        all.into_iter()
            .zip(partitions)
            .filter_map(|(disk, partition)| (!partition).then_some(disk))
            .collect()
    }

    /// `major minor name` and the fields: 3 sectors read, 7 sectors written,
    /// 10 milliseconds spent doing I/O.
    fn disk(line: &str) -> Option<DiskCounters> {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let name = *fields.get(2)?;
        if NOT_A_DISK.iter().any(|prefix| name.starts_with(prefix)) {
            return None;
        }
        let field = |at: usize| fields.get(at + 2)?.parse::<u64>().ok();
        Some(DiskCounters {
            name: name.to_owned(),
            model: None,
            size: None,
            read_bytes: field(3)?.checked_mul(SECTOR)?,
            written_bytes: field(7)?.checked_mul(SECTOR)?,
            busy: BusyTime::InFlightMs(field(10)?),
        })
    }

    /// `sda1` of `sda`, `nvme0n1p1` of `nvme0n1`: a disk whose name ends in a
    /// digit puts a `p` before the partition number.
    fn is_partition_of(name: &str, whole: &str) -> bool {
        let Some(rest) = name.strip_prefix(whole) else {
            return false;
        };
        let number = if whole.ends_with(|c: char| c.is_ascii_digit()) {
            rest.strip_prefix('p')
        } else {
            Some(rest)
        };
        number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }
}

/// `IOCTL_DISK_PERFORMANCE` on `\\.\PhysicalDriveN` (`DISK_PERFORMANCE`, ntdddisk.h).
pub mod windows {
    use super::{BusyTime, DiskCounters};

    /// The counters of one `DISK_PERFORMANCE` record; the times are in 100 ns.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Performance {
        pub bytes_read: u64,
        pub bytes_written: u64,
        pub idle_time: u64,
        pub query_time: u64,
    }

    /// The name of a disk, as Task Manager gives it.
    fn disk_name(number: u32) -> String {
        format!("Disk {number}")
    }

    /// The disks of a `VOLUME_DISK_EXTENTS`: the number of extents, then from
    /// byte 8 one record of 24 bytes each, which starts with its disk number.
    pub fn extent_disks(extents: &[u8]) -> Option<Vec<String>> {
        let count = u32::from_ne_bytes(*extents.first_chunk()?);
        let (records, _) = extents.get(8..)?.as_chunks::<24>();
        let mut names = Vec::new();
        for record in records.iter().take(usize::try_from(count).ok()?) {
            let name = disk_name(u32::from_ne_bytes(*record.first_chunk()?));
            if !names.contains(&name) {
                names.push(name);
            }
        }
        Some(names)
    }

    /// The disk of this number, with its counters.
    pub fn counters(number: u32, record: Performance) -> DiskCounters {
        DiskCounters {
            name: disk_name(number),
            model: None,
            size: None,
            read_bytes: record.bytes_read,
            written_bytes: record.bytes_written,
            busy: BusyTime::Idle {
                idle: record.idle_time,
                query: record.query_time,
            },
        }
    }

    /// The product id of a `STORAGE_DEVICE_DESCRIPTOR`, which holds the
    /// offset of a NUL-terminated text at byte 16.
    pub fn product_id(descriptor: &[u8]) -> Option<String> {
        let offset = u32::from_ne_bytes(*descriptor.get(16..)?.first_chunk()?);
        let text = descriptor.get(usize::try_from(offset).ok().filter(|at| *at > 0)?..)?;
        let end = text
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(text.len());
        let id = String::from_utf8_lossy(text.get(..end)?).trim().to_owned();
        (!id.is_empty()).then_some(id)
    }
}

/// The `Statistics` of each `IOBlockStorageDriver` in the `IOKit` registry
/// (IOBlockStorageDriver.h).
pub mod macos {
    use super::{BusyTime, DiskCounters};

    pub const BYTES_READ: &str = "Bytes (Read)";
    pub const BYTES_WRITTEN: &str = "Bytes (Write)";

    /// The counters of the disk of this BSD name, from its statistics.
    pub fn counters(
        bsd_name: &str,
        statistic: impl Fn(&str) -> Option<u64>,
    ) -> Option<DiskCounters> {
        Some(DiskCounters {
            name: bsd_name.to_owned(),
            model: None,
            size: None,
            read_bytes: statistic(BYTES_READ)?,
            written_bytes: statistic(BYTES_WRITTEN)?,
            busy: BusyTime::NotGiven,
        })
    }
}

#[cfg(windows)]
mod native_windows;
#[cfg(windows)]
use native_windows as native;

#[cfg(target_os = "linux")]
mod native_linux;
#[cfg(target_os = "linux")]
use native_linux as native;

#[cfg(target_os = "macos")]
mod native_macos;
#[cfg(target_os = "macos")]
use native_macos as native;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod native {
    use super::DiskCounters;
    use crate::{Known, Unknown};

    #[derive(Debug, Default)]
    pub(super) struct State;

    pub(super) fn read(_state: &mut State) -> Known<Vec<DiskCounters>> {
        Err(Unknown::NotSupported)
    }

    pub(super) fn of_volume(_volume: &str) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
