//! The files that a container changed since it was made.

use bollard::models::{ChangeType, FilesystemChange};
use serde::Serialize;

/// The changes of one answer (ADR-0105 D21).
const MOST: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub kind: ChangeKind,
    pub path: String,
}

/// In the order of the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Changed,
    Added,
    Deleted,
}

/// The changes by kind, and whether some are left out. The engine names each folder
/// above a change as changed too: that says nothing, so it is no change here.
pub(super) fn changes(mut found: Vec<FilesystemChange>) -> (Vec<Change>, bool) {
    // A folder comes right before what is in it.
    found.sort_by(|a, b| a.path.split('/').cmp(b.path.split('/')));
    let next = found.iter().skip(1).map(Some).chain([None]);
    let only_holds = |change: &FilesystemChange, next: Option<&FilesystemChange>| {
        let inside = next.and_then(|next| next.path.strip_prefix(&change.path));
        change.kind == ChangeType::_0 && inside.is_some_and(|rest| rest.starts_with('/'))
    };
    let real = found.iter().zip(next);
    let real = real.filter(|(change, next)| !only_holds(change, *next));
    let mut changes: Vec<Change> = real.map(|(change, _)| shown(change)).collect();
    changes.sort_by_key(|change| change.kind);
    let is_cut = changes.len() > MOST;
    changes.truncate(MOST);
    (changes, is_cut)
}

fn shown(change: &FilesystemChange) -> Change {
    Change {
        kind: match change.kind {
            ChangeType::_0 => ChangeKind::Changed,
            ChangeType::_1 => ChangeKind::Added,
            ChangeType::_2 => ChangeKind::Deleted,
        },
        path: change.path.clone(),
    }
}
