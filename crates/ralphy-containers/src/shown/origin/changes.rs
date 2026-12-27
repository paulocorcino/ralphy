//! The files that a container changed since it was made.

use bollard::models::{ChangeType, FilesystemChange};
use serde::de::{DeserializeSeed as _, SeqAccess, Visitor};
use serde::{Deserializer, Serialize};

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

/// The changes in `body`, the answer of the engine, by kind, and whether some are left
/// out. `is_cut`: the answer goes on after `body`.
pub(crate) fn changes(body: &[u8], is_cut: bool) -> Result<(Vec<Change>, bool), serde_json::Error> {
    let mut found = Vec::new();
    let read = Into(&mut found).deserialize(&mut serde_json::Deserializer::from_slice(body));
    // The end of a cut answer is no JSON.
    if !is_cut {
        read?;
    }
    let (changes, is_over) = by_kind(found);
    Ok((changes, is_over || is_cut))
}

/// Keeps each item that was read, also when the next one is not whole.
struct Into<'a>(&'a mut Vec<FilesystemChange>);

impl<'de> serde::de::DeserializeSeed<'de> for Into<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<(), D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Into<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a list of changes, or null")
    }

    /// Docker says `null` for no change.
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        while let Some(item) = items.next_element()? {
            self.0.push(item);
        }
        Ok(())
    }
}

/// The changes by kind, and whether some are left out. The engine names each folder
/// above a change as changed too: that says nothing, so it is no change here.
fn by_kind(mut found: Vec<FilesystemChange>) -> (Vec<Change>, bool) {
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
