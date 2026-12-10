//! The vault entries: add, capture, mark and remove, with the limits of ADR-0092 D8. No I/O.

use sha2::{Digest, Sha256};

use super::body::{Anchor, Body, Entry, EntryState, Secret, Version};

const MIB: u64 = 1024 * 1024;
/// The largest file one entry keeps.
pub(crate) const ENTRY_LIMIT: u64 = 2 * MIB;
/// The largest sum of every kept version and value in one vault.
pub(crate) const VAULT_LIMIT: u64 = 20 * MIB;
/// The earlier versions each entry keeps beside its current one.
pub(crate) const EARLIER_VERSIONS: usize = 10;

/// The content of a file at one moment.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Snapshot<'a> {
    pub(crate) content: &'a [u8],
    pub(crate) executable: bool,
    /// RFC 3339.
    pub(crate) time: &'a str,
}

/// What a capture did to the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Captured {
    Unchanged,
    Recorded { dropped: usize },
}

/// Why a capture changed nothing; the error never names the path or the content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum EntryError {
    #[error("the file is larger than 2 MB")]
    TooLarge,
    #[error("the vault is full: its current values pass 20 MB")]
    VaultFull,
    #[error("the vault has no entry for this path")]
    NoEntry,
}

/// Adds `path` as a new entry, or captures it when the vault already has it.
pub(crate) fn add(body: &mut Body, path: &str, file: Snapshot<'_>) -> Result<Captured, EntryError> {
    if find(body, path).is_some() {
        return capture(body, path, file);
    }
    let size = size_of(file.content);
    if size > ENTRY_LIMIT {
        return Err(EntryError::TooLarge);
    }
    if current_total(body) + size > VAULT_LIMIT {
        return Err(EntryError::VaultFull);
    }
    body.entries.push(Entry {
        path: path.to_owned(),
        anchor: Anchor::Checkout,
        executable: file.executable,
        state: EntryState::Current,
        versions: vec![version(file)],
    });
    Ok(Captured::Recorded {
        dropped: make_room(body),
    })
}

/// Adds `secret` when the vault has no secret of its name; refused when its current values
/// would put the vault past its limit, as a new entry is.
pub(crate) fn add_secret(body: &mut Body, secret: Secret) -> Result<Captured, EntryError> {
    if body.secrets.iter().any(|s| s.name == secret.name) {
        return Ok(Captured::Unchanged);
    }
    let values = secret.fields.iter().filter_map(|f| f.values.last());
    let size: u64 = values.map(|v| size_of_text(&v.value)).sum();
    if current_total(body) + size > VAULT_LIMIT {
        return Err(EntryError::VaultFull);
    }
    body.secrets.push(secret);
    Ok(Captured::Recorded {
        dropped: make_room(body),
    })
}

/// Records `file` as the current version of the entry when its hash changed.
///
/// A file that does not fit marks the entry `over-limit` and keeps its last good version.
pub(crate) fn capture(
    body: &mut Body,
    path: &str,
    file: Snapshot<'_>,
) -> Result<Captured, EntryError> {
    let fits = check_fits(body, path, file.content);
    let entry = find_mut(body, path).ok_or(EntryError::NoEntry)?;
    if let Err(err) = fits {
        entry.state = EntryState::OverLimit;
        return Err(err);
    }
    entry.state = EntryState::Current;
    entry.executable = file.executable;
    let hash = hash_of(file.content);
    if entry.versions.last().is_some_and(|last| last.hash == hash) {
        return Ok(Captured::Unchanged);
    }
    entry.versions.push(version(file));
    let excess = entry.versions.len().saturating_sub(EARLIER_VERSIONS + 1);
    entry.versions.drain(..excess);
    Ok(Captured::Recorded {
        dropped: make_room(body),
    })
}

/// Marks the entry of a file that is gone from disk; its versions stay.
pub(crate) fn mark_missing(body: &mut Body, path: &str) -> bool {
    let Some(entry) = find_mut(body, path) else {
        return false;
    };
    entry.state = EntryState::Missing;
    true
}

/// Takes the entry out of the body; the file on disk is not the model's concern.
pub(crate) fn remove(body: &mut Body, path: &str) -> bool {
    let before = body.entries.len();
    body.entries.retain(|entry| entry.path != path);
    body.entries.len() != before
}

fn find<'a>(body: &'a Body, path: &str) -> Option<&'a Entry> {
    body.entries.iter().find(|entry| entry.path == path)
}

fn find_mut<'a>(body: &'a mut Body, path: &str) -> Option<&'a mut Entry> {
    body.entries.iter_mut().find(|entry| entry.path == path)
}

/// Refuses content over the entry limit, or one that would put the current values past the
/// vault limit; earlier versions can always be dropped, so they do not count here.
fn check_fits(body: &Body, path: &str, content: &[u8]) -> Result<(), EntryError> {
    let size = size_of(content);
    if size > ENTRY_LIMIT {
        return Err(EntryError::TooLarge);
    }
    let replaced = find(body, path)
        .and_then(|entry| entry.versions.last())
        .map_or(0, |last| last.size);
    if current_total(body) - replaced + size > VAULT_LIMIT {
        return Err(EntryError::VaultFull);
    }
    Ok(())
}

fn version(file: Snapshot<'_>) -> Version {
    Version {
        hash: hash_of(file.content),
        time: file.time.to_owned(),
        size: size_of(file.content),
        content: file.content.to_vec(),
    }
}

pub(crate) fn hash_of(content: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(content))
}

fn size_of(content: &[u8]) -> u64 {
    u64::try_from(content.len()).unwrap_or(u64::MAX)
}

fn size_of_text(text: &str) -> u64 {
    size_of(text.as_bytes())
}

/// The size of the current version of every entry and the current value of every field.
pub(crate) fn current_total(body: &Body) -> u64 {
    let entries = body
        .entries
        .iter()
        .filter_map(|e| e.versions.last())
        .map(|v| v.size);
    let fields = body.secrets.iter().flat_map(|s| &s.fields);
    let values = fields
        .filter_map(|f| f.values.last())
        .map(|v| size_of_text(&v.value));
    entries.chain(values).sum()
}

/// The size of every kept version and value.
fn total(body: &Body) -> u64 {
    let entries = body
        .entries
        .iter()
        .flat_map(|e| &e.versions)
        .map(|v| v.size);
    let fields = body.secrets.iter().flat_map(|s| &s.fields);
    let values = fields
        .flat_map(|f| &f.values)
        .map(|v| size_of_text(&v.value));
    entries.chain(values).sum()
}

/// Drops the oldest earlier versions of the whole vault until it fits; returns how many.
pub(crate) fn make_room(body: &mut Body) -> usize {
    let mut dropped = 0;
    while total(body) > VAULT_LIMIT {
        let Some(oldest) = oldest_earlier(body) else {
            break;
        };
        if !drop_earlier(body, oldest) {
            break;
        }
        dropped += 1;
    }
    dropped
}

fn drop_earlier(body: &mut Body, at: Earlier) -> bool {
    match at {
        Earlier::Entry(entry) => drop_first(body.entries.get_mut(entry).map(|e| &mut e.versions)),
        Earlier::Field { secret, field } => {
            let field = body
                .secrets
                .get_mut(secret)
                .and_then(|s| s.fields.get_mut(field));
            drop_first(field.map(|f| &mut f.values))
        }
    }
}

/// Removes the oldest item of a list of versions or values.
fn drop_first<T>(list: Option<&mut Vec<T>>) -> bool {
    match list {
        Some(list) if !list.is_empty() => {
            list.remove(0);
            true
        }
        _ => false,
    }
}

/// Where the oldest earlier version or value of a vault is.
#[derive(Debug, Clone, Copy)]
enum Earlier {
    Entry(usize),
    Field { secret: usize, field: usize },
}

fn oldest_earlier(body: &Body) -> Option<Earlier> {
    let entries = body
        .entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let first = entry
                .versions
                .first()
                .filter(|_| entry.versions.len() > 1)?;
            Some((moment(&first.time), Earlier::Entry(index)))
        });
    let fields = body.secrets.iter().enumerate().flat_map(|(secret, s)| {
        s.fields.iter().enumerate().filter_map(move |(field, f)| {
            let first = f.values.first().filter(|_| f.values.len() > 1)?;
            Some((moment(&first.time), Earlier::Field { secret, field }))
        })
    });
    entries
        .chain(fields)
        .min_by_key(|(time, _)| *time)
        .map(|(_, at)| at)
}

/// The instant of an RFC 3339 time; a time that does not parse counts as the oldest.
fn moment(time: &str) -> Option<jiff::Timestamp> {
    time.parse().ok()
}
