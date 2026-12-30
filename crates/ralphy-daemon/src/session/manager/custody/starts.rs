//! What the custody record keeps for the automatic start (ADR-0083 amendment
//! 2026-12-28): the consoles still to start, and the starts of the daemon that
//! did not settle.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use super::orphans::live_root;
use super::{read_file, write_file, Custody, Entry};
use crate::session::manager::SessionManager;

/// After this many starts in a row that did not settle, the daemon starts no
/// console by itself. One is not enough: a computer that restarts just after
/// the login looks the same.
const MOST_UNSETTLED: u32 = 2;

/// The starts that did not settle: before this one, and with it.
#[derive(Debug, Default)]
pub(super) struct Starts {
    before: AtomicU32,
    unsettled: AtomicU32,
}

impl Starts {
    /// A daemon that starts after `before` starts that did not settle.
    pub(super) fn after(before: u32) -> Self {
        Self {
            before: AtomicU32::new(before),
            unsettled: AtomicU32::new(before),
        }
    }

    pub(super) fn begin(&self) {
        let before = self.before.load(Ordering::SeqCst);
        let with_this = before.saturating_add(1);
        self.unsettled.store(with_this, Ordering::SeqCst);
    }

    /// A reboot ends the row: the system stopped the daemon.
    pub(super) fn begin_after_reboot(&self) {
        self.before.store(0, Ordering::SeqCst);
        self.begin();
    }

    pub(super) fn unsettled(&self) -> u32 {
        self.unsettled.load(Ordering::SeqCst)
    }
}

impl Entry {
    /// The daemon that hosted the console is gone. An agent that was active is
    /// still to start.
    pub(super) fn end_at_start(&mut self) {
        self.to_start |= !self.ended && self.kind == "agent" && self.record.is_some();
        self.ended = true;
    }
}

impl Custody {
    /// Take the start mark off each entry that `of` picks.
    pub(super) fn drop_marks(&self, of: impl Fn(&Entry) -> bool) {
        let mut entries = self.entries();
        let mut changed = false;
        for entry in entries.iter_mut().filter(|e| e.to_start && of(e)) {
            entry.to_start = false;
            changed = true;
        }
        drop(entries);
        if changed {
            self.write();
        }
    }

    /// Another live daemon's record is left as it is.
    fn settle(&self) {
        let unsettled = self.starts.unsettled.swap(0, Ordering::SeqCst);
        if unsettled > 0 && self.found_a_file() && self.writer_alive_elsewhere(live_root).is_none()
        {
            self.write();
        }
    }
}

impl SessionManager {
    /// The desk records whose consoles the daemon still has to start.
    pub(crate) fn records_to_start(&self) -> BTreeSet<String> {
        let entries = self.custody.entries();
        let marked = entries.iter().filter(|e| e.to_start);
        marked.filter_map(|e| e.record.clone()).collect()
    }

    /// The console of `record` did not start: it stays inactive.
    pub(crate) fn drop_start_mark(&self, record: &str) {
        self.custody
            .drop_marks(|e| e.record.as_deref() == Some(record));
    }

    pub(crate) fn drop_start_marks(&self) {
        self.custody.drop_marks(|_| true);
    }

    /// Whether the last starts of the daemon did not settle, so this one starts
    /// no console by itself.
    pub(crate) fn starts_are_blocked(&self) -> bool {
        self.custody.starts.before.load(Ordering::SeqCst) >= MOST_UNSETTLED
    }

    /// This start of the daemon went well.
    pub(crate) fn settle_start(&self) {
        self.custody.settle();
    }
}

/// Mark every console that the store `store` keeps as inactive, with no start by
/// itself on any desk.
pub(crate) fn end_every_kept_console(store: &Path) -> anyhow::Result<()> {
    let path = store.join("consoles").join("custody.json");
    let Some(mut file) = read_file(&path) else {
        return Ok(());
    };
    for entry in &mut file.consoles {
        entry.ended = true;
        entry.to_start = false;
        entry.other_desks = super::desks::OtherDesks::default();
    }
    write_file(&path, &file)
}

#[cfg(test)]
mod tests;
