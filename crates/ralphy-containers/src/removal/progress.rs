//! What became of each confirmed item so far. A removal that is cut leaves it here,
//! so its report never says more than is known.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{ConfirmedItem, ItemKind, KeptItem, KeptWhy, RemovalReport, ReportedItem};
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
    pub(super) stopped: bool,
    pub(super) tags_gone: Vec<String>,
}

impl From<KeptWhy> for Kept {
    fn from(why: KeptWhy) -> Self {
        Self {
            why,
            used_by: Vec::new(),
            text: None,
            stopped: false,
            tags_gone: Vec::new(),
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
    /// A call that can change it was sent, or is about to be.
    Begun,
    Ended(Outcome),
}

/// The confirmed items of one removal, in the order of the request.
#[derive(Debug)]
pub struct RemovalProgress(Mutex<Vec<(ConfirmedItem, Standing)>>);

impl RemovalProgress {
    pub fn of(items: Vec<ConfirmedItem>) -> Self {
        let waiting = items.into_iter().map(|item| (item, Standing::Waiting));
        Self(Mutex::new(waiting.collect()))
    }

    fn items(&self) -> MutexGuard<'_, Vec<(ConfirmedItem, Standing)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the operator confirmed the item.
    pub(super) fn has(&self, kind: ItemKind, id: &str) -> bool {
        let items = self.items();
        items
            .iter()
            .any(|(item, _)| (item.kind, item.id.as_str()) == (kind, id))
    }

    /// The items of `kind` that had no turn.
    pub(super) fn waiting(&self, kind: ItemKind) -> Vec<ConfirmedItem> {
        let items = self.items();
        let waits = items
            .iter()
            .filter(|(item, now)| item.kind == kind && *now == Standing::Waiting);
        waits.map(|(item, _)| item.clone()).collect()
    }

    pub(super) fn begin(&self, item: &ConfirmedItem) {
        self.set(item, Standing::Begun);
    }

    pub(super) fn end(&self, item: &ConfirmedItem, outcome: Outcome) {
        self.set(item, Standing::Ended(outcome));
    }

    fn set(&self, item: &ConfirmedItem, now: Standing) {
        let mut items = self.items();
        let known = items.iter_mut().find(|(known, _)| known == item);
        if let Some((_, standing)) = known {
            *standing = now;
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
        for (item, standing) in self.items().iter() {
            let (kind, id) = (item.kind, item.id.clone());
            match standing {
                Standing::Ended(Outcome::Removed) => {
                    report.removed.push(ReportedItem { kind, id });
                }
                Standing::Begun | Standing::Ended(Outcome::Unknown) => {
                    report.unknown.push(ReportedItem { kind, id });
                }
                Standing::Waiting => report.kept.push(kept_item(item, rest.into())),
                Standing::Ended(Outcome::Kept(kept)) => {
                    report.kept.push(kept_item(item, kept.clone()));
                }
            }
        }
        report
    }
}

fn kept_item(item: &ConfirmedItem, kept: Kept) -> KeptItem {
    KeptItem {
        kind: item.kind,
        id: item.id.clone(),
        why: kept.why,
        used_by: kept.used_by,
        engine_text: kept.text,
        stopped: kept.stopped,
        tags_gone: kept.tags_gone,
    }
}
