//! What became of each confirmed item so far. A removal that is cut leaves it here,
//! so its report never says more than is known.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{ConfirmedItem, ItemKind, KeptItem, KeptWhy};
use super::{RemovalReport, ReportedItem, UnknownItem};
use crate::EngineText;

/// How the turn of an item ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outcome {
    Removed,
    Kept(Kept),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Kept {
    pub(super) why: KeptWhy,
    pub(super) used_by: Vec<String>,
    pub(super) text: Option<EngineText>,
}

impl From<KeptWhy> for Kept {
    fn from(why: KeptWhy) -> Self {
        Self {
            why,
            used_by: Vec::new(),
            text: None,
        }
    }
}

impl From<super::blocked::Blocked> for Kept {
    fn from(blocked: super::blocked::Blocked) -> Self {
        Self {
            used_by: blocked.by,
            ..blocked.why.into()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Standing {
    Waiting,
    /// The step of another item can take it, or took it. It still gets its own turn.
    Taken,
    /// A call that can change it was sent, or is about to be.
    Begun,
    Ended(Outcome),
}

#[derive(Debug)]
struct Entry {
    item: ConfirmedItem,
    now: Standing,
    /// The removal stopped this container.
    stopped: bool,
    /// The tags of the image that the removal took.
    tags_gone: Vec<String>,
    /// The other volumes that were gone after the removal of this one.
    gone_too: Vec<String>,
    /// Nothing says yet if one of those is gone.
    alike_unchecked: bool,
}

impl Entry {
    fn is(&self, kind: ItemKind, id: &str) -> bool {
        (self.item.kind, self.item.id.as_str()) == (kind, id)
    }
}

/// The confirmed items of one removal, in the order of the request.
#[derive(Debug)]
pub struct RemovalProgress(Mutex<Vec<Entry>>);

impl RemovalProgress {
    pub fn of(items: Vec<ConfirmedItem>) -> Self {
        let entry = |item| Entry {
            item,
            now: Standing::Waiting,
            stopped: false,
            tags_gone: Vec::new(),
            gone_too: Vec::new(),
            alike_unchecked: false,
        };
        Self(Mutex::new(items.into_iter().map(entry).collect()))
    }

    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The item, when the operator confirmed it.
    pub(super) fn confirmed(&self, kind: ItemKind, id: &str) -> Option<ConfirmedItem> {
        let entries = self.entries();
        let found = entries.iter().find(|entry| entry.is(kind, id));
        found.map(|entry| entry.item.clone())
    }

    /// The items of `kind` that had no turn of their own.
    pub(super) fn waiting(&self, kind: ItemKind) -> Vec<ConfirmedItem> {
        let entries = self.entries();
        let is_next = |entry: &&Entry| {
            entry.item.kind == kind && matches!(entry.now, Standing::Waiting | Standing::Taken)
        };
        let waits = entries.iter().filter(is_next);
        waits.map(|entry| entry.item.clone()).collect()
    }

    pub(super) fn begin(&self, item: &ConfirmedItem) {
        self.change(item, |entry| entry.now = Standing::Begun);
    }

    /// The step of another item begins, which can take the item `id` along.
    pub(super) fn take_along(&self, kind: ItemKind, id: &str) {
        let mut entries = self.entries();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.is(kind, id)) {
            if entry.now == Standing::Waiting {
                entry.now = Standing::Taken;
            }
        }
    }

    pub(super) fn is_taken(&self, item: &ConfirmedItem) -> bool {
        let entries = self.entries();
        let mut entries = entries.iter();
        entries.any(|entry| entry.is(item.kind, &item.id) && entry.now == Standing::Taken)
    }

    pub(super) fn stopped(&self, item: &ConfirmedItem) {
        self.change(item, |entry| entry.stopped = true);
    }

    pub(super) fn untagged(&self, item: &ConfirmedItem, tag: &str) {
        self.change(item, |entry| entry.tags_gone.push(tag.to_owned()));
    }

    pub(super) fn gone_too(&self, item: &ConfirmedItem, names: Vec<String>) {
        self.change(item, |entry| entry.gone_too = names);
    }

    pub(super) fn alike_unchecked(&self, item: &ConfirmedItem, is_unchecked: bool) {
        self.change(item, |entry| entry.alike_unchecked = is_unchecked);
    }

    pub(super) fn end(&self, item: &ConfirmedItem, outcome: Outcome) {
        self.change(item, |entry| entry.now = Standing::Ended(outcome));
    }

    fn change(&self, item: &ConfirmedItem, change: impl FnOnce(&mut Entry)) {
        let mut entries = self.entries();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.item == *item) {
            change(entry);
        }
    }

    /// What is known now. An item that was begun and has no end is unknown, and one that
    /// had no turn is kept: the daemon `is_ending`, or the time ended.
    pub fn report(&self, is_ending: bool) -> RemovalReport {
        let rest = if is_ending {
            KeptWhy::Stopping
        } else {
            KeptWhy::NoTime
        };
        let mut report = RemovalReport::default();
        for entry in self.entries().iter() {
            report.gone_too.extend_from_slice(&entry.gone_too);
            report.alike_unchecked |= entry.alike_unchecked;
            match &entry.now {
                Standing::Ended(Outcome::Removed) => report.removed.push(ReportedItem {
                    kind: entry.item.kind,
                    id: entry.item.id.clone(),
                }),
                Standing::Taken | Standing::Begun | Standing::Ended(Outcome::Unknown) => {
                    report.unknown.push(unknown_item(entry));
                }
                Standing::Waiting => report.kept.push(kept_item(entry, rest.into())),
                Standing::Ended(Outcome::Kept(kept)) => {
                    report.kept.push(kept_item(entry, kept.clone()));
                }
            }
        }
        report
    }
}

fn unknown_item(entry: &Entry) -> UnknownItem {
    UnknownItem {
        kind: entry.item.kind,
        id: entry.item.id.clone(),
        stopped: entry.stopped,
        tags_gone: entry.tags_gone.clone(),
    }
}

fn kept_item(entry: &Entry, kept: Kept) -> KeptItem {
    KeptItem {
        kind: entry.item.kind,
        id: entry.item.id.clone(),
        why: kept.why,
        used_by: kept.used_by,
        engine_text: kept.text,
        stopped: entry.stopped,
        tags_gone: entry.tags_gone.clone(),
    }
}
