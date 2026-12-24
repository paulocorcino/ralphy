//! The warnings of this machine (ADR-0107 D12): memory short for 30 s and a
//! nearly full local disk each open an attention request, with no page open.
//! The limits are policy, not facts, so they live here and not in
//! `ralphy-machine`. The requests live in memory and end with the daemon.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use ralphy_machine::{Level, MemoryInputs, MemoryState, ShortOf, Unknown, Volume, Volumes};

use crate::attention::{AttentionRequest, Kind};

/// The warnings of this daemon's machine, read by the attention list.
pub(crate) static WARNINGS: LazyLock<Warnings> = LazyLock::new(|| Warnings::new(MACHINE_NAME));

/// The machine's name: the daemon identity's name. A unit test never reads
/// the operator's store.
#[cfg(not(test))]
const MACHINE_NAME: fn() -> String = crate::vault::host_name;
#[cfg(test)]
const MACHINE_NAME: fn() -> String = || "box".to_owned();

/// How long the memory state is "short" before its request opens.
const SHORT_FOR_MS: u64 = 30_000;

/// A gigabyte, as a disk's size is sold.
pub(crate) const GB: u64 = 1_000_000_000;

const MEMORY_ID: &str = "machine-memory";
const DISK_ID: &str = "machine-disk:";

/// An open request: when it opened, the machine's name then, and what it says now.
struct Open {
    since: String,
    name: String,
    detail: String,
}

#[derive(Default)]
struct MemoryRule {
    state: Option<MemoryState>,
    /// The time of the first reading of an unbroken run of "short" readings.
    short_from: Option<u64>,
    open: Option<Open>,
}

#[derive(Default)]
struct Inner {
    memory: MemoryRule,
    /// The open disk requests, by mount.
    disks: BTreeMap<String, Open>,
    /// The mounts whose space could not be read, logged once each.
    unreadable: BTreeSet<String>,
    /// Whether the failed list of volumes was logged.
    list_failed: bool,
}

impl Inner {
    /// Log each mount of `unreadable` the first time its space cannot be read.
    fn log_unreadable(&mut self, unreadable: &[String]) {
        for mount in unreadable {
            if self.unreadable.insert(mount.clone()) {
                tracing::warn!(mount, "the free space of a volume cannot be read");
            }
        }
    }
}

/// The open machine warnings.
pub(crate) struct Warnings {
    name: fn() -> String,
    inner: Mutex<Inner>,
}

impl Warnings {
    /// Warnings that name the machine with `name`, read when a request opens.
    pub(crate) fn new(name: fn() -> String) -> Self {
        Self {
            name,
            inner: Mutex::default(),
        }
    }

    /// Feed the memory reading taken at `at_ms`; `None` when it was not read.
    /// The request opens when the state was "short" in every reading for 30 s,
    /// and ends at the first "normal" one.
    pub(crate) fn memory(&self, at_ms: u64, inputs: Option<MemoryInputs>) {
        let mut inner = self.lock();
        let rule = &mut inner.memory;
        let state = inputs.and_then(|inputs| inputs.state(rule.state));
        rule.state = state;
        let Some(state) = state else {
            rule.short_from = None;
            return;
        };
        if state.level != Level::Short {
            rule.short_from = None;
        }
        if state.level == Level::Normal {
            rule.open = None;
            return;
        }
        let detail = state
            .short_of
            .map_or("physical memory", resource)
            .to_owned();
        if let Some(open) = &mut rule.open {
            open.detail = detail;
            return;
        }
        let from = *rule.short_from.get_or_insert(at_ms);
        if at_ms.saturating_sub(from) >= SHORT_FOR_MS {
            rule.open = Some(self.open(at_ms, detail));
        }
    }

    /// Feed the local fixed volumes read at `at_ms`. A volume opens its request
    /// under 5 % and under 5 GB free, and ends it above 10 % or above 10 GB.
    pub(crate) fn disks(&self, at_ms: u64, volumes: &Volumes) {
        let mut inner = self.lock();
        inner.list_failed = false;
        inner.log_unreadable(&volumes.unreadable);
        inner.log_unreadable(&zero_sized(volumes));
        inner.disks.retain(|mount, _| {
            volumes.unreadable.contains(mount) || volumes.volumes.iter().any(|v| v.mount == *mount)
        });
        for volume in volumes.volumes.iter().filter(|v| v.total > 0) {
            match inner.disks.get_mut(&volume.mount) {
                Some(_) if ends(volume) => drop(inner.disks.remove(&volume.mount)),
                Some(open) => open.detail = disk_detail(volume),
                None if opens(volume) => {
                    let open = self.open(at_ms, disk_detail(volume));
                    inner.disks.insert(volume.mount.clone(), open);
                }
                None => {}
            }
        }
    }

    /// The list of volumes could not be read: the open requests stay, and the
    /// failure is logged once until a list is read again.
    pub(crate) fn disks_unread(&self, why: Unknown) {
        let mut inner = self.lock();
        if !inner.list_failed {
            inner.list_failed = true;
            tracing::warn!(?why, "the local volumes cannot be listed");
        }
    }

    /// The open warnings as requests of the attention list: memory first,
    /// then the disks by mount.
    pub(crate) fn requests(&self) -> Vec<AttentionRequest> {
        let inner = self.lock();
        let memory = inner
            .memory
            .open
            .as_ref()
            .map(|open| request(Kind::MemoryShort, MEMORY_ID.to_owned(), open));
        let disks = inner
            .disks
            .iter()
            .map(|(mount, open)| request(Kind::DiskNearlyFull, disk_id(mount), open));
        memory.into_iter().chain(disks).collect()
    }

    fn open(&self, at_ms: u64, detail: String) -> Open {
        let at = i64::try_from(at_ms)
            .ok()
            .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
            .unwrap_or_else(jiff::Timestamp::now);
        Open {
            since: ralphy_time::secs_z(at),
            name: (self.name)(),
            detail,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn request(kind: Kind, id: String, open: &Open) -> AttentionRequest {
    AttentionRequest {
        id,
        kind,
        vendor: String::new(),
        console: None,
        name: Some(open.name.clone()),
        repo: None,
        run: None,
        issue: None,
        since: open.since.clone(),
        detail: Some(open.detail.clone()),
        dismissable: kind.dismissable(),
    }
}

/// `machine-disk:<mount>`, with `%` and `/` of the mount percent-encoded: a `/`
/// in an id reads as a peer's id (`<daemon_id>/<id>`).
fn disk_id(mount: &str) -> String {
    let mount = mount.replace('%', "%25").replace('/', "%2F");
    format!("{DISK_ID}{mount}")
}

/// What a memory request says is short.
fn resource(short_of: ShortOf) -> &'static str {
    match short_of {
        ShortOf::Physical => "physical memory",
        // The word of the load summary for the commit of Windows.
        ShortOf::Commit => "reserved memory",
        ShortOf::Swap => "swap",
    }
}

/// The mounts that report a size of 0 bytes: an unknown, read as unreadable.
fn zero_sized(volumes: &Volumes) -> Vec<String> {
    let zero = volumes.volumes.iter().filter(|v| v.total == 0);
    zero.map(|v| v.mount.clone()).collect()
}

/// Under 5 % and under 5 GB free.
fn opens(volume: &Volume) -> bool {
    volume.free < 5 * GB && free_percent_under(volume, 5)
}

/// Above 10 % or above 10 GB free.
fn ends(volume: &Volume) -> bool {
    volume.free > 10 * GB || free_hundredths(volume) > 1_000
}

/// Whether the free share of `volume` is under `percent`.
fn free_percent_under(volume: &Volume, percent: u64) -> bool {
    free_hundredths(volume) < percent * 100
}

/// The free share of `volume` in hundredths of a percent; `disks` never asks it of 0 bytes.
fn free_hundredths(volume: &Volume) -> u64 {
    let share = u128::from(volume.free) * 10_000 / u128::from(volume.total).max(1);
    u64::try_from(share).unwrap_or(u64::MAX)
}

/// `<mount> has <free> free (<n> %)`, the free space in GB with one decimal.
fn disk_detail(volume: &Volume) -> String {
    let tenths = volume.free / (GB / 10);
    let percent = free_hundredths(volume) / 100;
    format!(
        "{} has {}.{} GB free ({percent} %)",
        volume.mount,
        tenths / 10,
        tenths % 10
    )
}

#[cfg(test)]
mod tests;
