//! The replacement of the peer key, host by host (ADR-0110 D6). A copy of the old key
//! file still signs in to every host, so a new key takes its place. The record is
//! written before the first file of the new key, so a stop at any step continues
//! from it.
//!
//! Each function holds the lock of the key for its own work only. The caller runs
//! `ssh` between two of them, and never while the lock is held.

use std::path::Path;

use anyhow::{ensure, Context, Result};

use super::generation::{self, Generation};
use super::{
    check, current_key_path, current_public_line, exists, key_body, make_files, open, public_line,
    public_line_of, KeyLock, NewKey, PeerKey,
};
use crate::peer::{write_descriptor, PeerDescriptor};

mod record;
#[cfg(test)]
mod tests;

use record::{record_path, uses_peer_key, Known};
pub use record::{ForgottenHost, HostLines, OldBody, Replacement};

/// What [`use_new_key`] did.
#[derive(Debug)]
pub struct Switch {
    /// Whether the new key is the one in use.
    pub in_use: bool,
    /// Why a file of an old key is still there. The next run tries again.
    pub undeleted: Vec<anyhow::Error>,
}

/// The names of the hosts that the replacement of a store is not done with.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct HostsLeft {
    /// The next step needs an answer of each one. It still accepts the old key.
    pub waiting: Vec<String>,
    /// Removed while it did not answer: no run reaches it, and it can still accept the
    /// old key.
    pub forgotten: Vec<String>,
}

/// Reads the hosts that the replacement of `store` is not done with. It changes
/// nothing, and it needs no daemon.
pub fn hosts_left(store: &Path) -> Result<HostsLeft> {
    let Some(mut record) = Replacement::read(store)? else {
        return Ok(HostsLeft::default());
    };
    let known = Known::read(store);
    record.follow(store, &known)?;
    record.left(store, &known)
}

/// The generation that a replacement makes, which no pointer names yet.
pub(super) fn planned(store: &Path) -> Result<Option<Generation>> {
    Ok(Replacement::read(store)?.map(|record| record.generation()))
}

/// Starts the replacement of the peer key of `store`, or continues the one that
/// runs, with the hosts that the store knows now. `None` when there is no key.
pub fn begin(store: &Path) -> Result<Option<Replacement>> {
    let lock = KeyLock::take(store)?;
    let Some(mut record) = lock.replacement()? else {
        return Ok(None);
    };
    record.follow(store, &Known::read(store))?;
    record.save(&lock)?;
    Ok(Some(record))
}

/// The new key, made by `generate` when no host has its line yet. `generate` gets
/// a file that is there when an earlier run made it, and proves that it opens.
/// `None` when no replacement runs.
pub fn make_new_key(
    store: &Path,
    generate: impl FnOnce(&NewKey<'_>) -> Result<()>,
) -> Result<Option<PeerKey>> {
    let _lock = KeyLock::take(store)?;
    let Some(record) = Replacement::read(store)? else {
        return Ok(None);
    };
    let new = record.generation();
    let has_a_line = record.hosts.values().any(|lines| lines.new_line);
    if has_a_line || record.new_key_in_use(store)? {
        return open_new(store, &new).map(Some);
    }
    make_files(store, &new, generate).map(Some)
}

/// The new key of `record`; `None` when it is not made yet.
pub fn new_key(store: &Path, record: &Replacement) -> Result<Option<PeerKey>> {
    // Another run can be making it.
    let _lock = KeyLock::take(store)?;
    open(store, Some(&record.generation()))
}

fn open_new(store: &Path, new: &Generation) -> Result<PeerKey> {
    open(store, Some(new))?.with_context(|| {
        format!(
            "the new SSH key of Ralphy is gone, and a host already has its line. Delete the file \
             {}, so Ralphy makes another key",
            record_path(store).display()
        )
    })
}

/// A sign-in to the host `id` with the new key worked.
pub fn new_line_is_there(store: &Path, id: &str) -> Result<()> {
    change(store, |record| {
        if let Some(lines) = record.hosts.get_mut(id) {
            lines.new_line = true;
        }
        Ok(())
    })
}

/// The host `id` has no old line.
pub fn old_line_is_gone(store: &Path, id: &str) -> Result<()> {
    change(store, |record| {
        record.drop_forgotten(id);
        if let Some(lines) = record.hosts.get_mut(id) {
            lines.old_line_removed = true;
        }
        Ok(())
    })
}

/// The host `id` was removed, with every line of this computer.
pub fn host_is_removed(store: &Path, id: &str) -> Result<()> {
    change(store, |record| {
        record.drop_forgotten(id);
        record.hosts.remove(id);
        Ok(())
    })
}

/// `host` is removed while it does not answer: its lines stay on it.
pub fn host_is_forgotten(store: &Path, host: &PeerDescriptor) -> Result<()> {
    change(store, |record| {
        // The host can be one that no run has seen yet.
        if uses_peer_key(host) && !record.new_key_in_use(store)? {
            record.add_the_key_in_use(store)?;
            let lines = HostLines::of(host, false);
            record.hosts.entry(host.daemon_id.clone()).or_insert(lines);
        }
        record.forget(&host.daemon_id);
        Ok(())
    })
}

/// Changes the record, when a replacement runs.
fn change(store: &Path, how: impl FnOnce(&mut Replacement) -> Result<()>) -> Result<()> {
    if Replacement::read(store)?.is_none() {
        return Ok(());
    }
    let lock = KeyLock::take(store)?;
    let Some(mut record) = Replacement::read(store)? else {
        return Ok(());
    };
    how(&mut record)?;
    record.save(&lock)
}

/// Writes the descriptor of `host`, which `ralphy host add` signed in to with the
/// key file `key`. `lines` is what the host has of the replacement that runs;
/// `None` when it has no old line. It fails when the key in use is one that the
/// host does not have.
pub fn write_host(
    store: &Path,
    host: &PeerDescriptor,
    key: Option<&Path>,
    lines: Option<HostLines>,
) -> Result<()> {
    if !uses_peer_key(host) && Replacement::read(store)?.is_none() {
        return write_descriptor(store, host).map(|_| ());
    }
    // Against the step that moves the pointer.
    let lock = KeyLock::take(store)?;
    let record = Replacement::read(store)?;
    let has_new_line = lines.as_ref().is_some_and(|lines| lines.new_line);
    let is_new = match &record {
        Some(record) => record.new_key_in_use(store)?,
        None => false,
    };
    let signs_in = !uses_peer_key(host)
        || key == current_key_path(store)?.as_deref()
        || (is_new && has_new_line);
    if let Some(mut record) = record {
        // A stop before the descriptor is written makes it a forgotten host.
        if signs_in {
            record.set_lines(&host.daemon_id, lines);
        } else {
            record.set_lines(&host.daemon_id, Some(HostLines::of(host, false)));
            record.forget(&host.daemon_id);
        }
        record.save(&lock)?;
    }
    ensure!(
        signs_in,
        "the SSH key of Ralphy was replaced while {} was added: run this command again",
        host.name
    );
    write_descriptor(store, host).map(|_| ())
}

/// Makes the new key the one in use, once every host that uses the peer key has
/// its line, and deletes the files of the old one.
pub fn use_new_key(store: &Path) -> Result<Switch> {
    let lock = KeyLock::take(store)?;
    let Some(mut record) = Replacement::read(store)? else {
        return Ok(Switch {
            in_use: true,
            undeleted: Vec::new(),
        });
    };
    if !record.new_key_in_use(store)? {
        let known = Known::read(store);
        record.follow(store, &known)?;
        record.save(&lock)?;
        if !record.every_host_has_the_new_line(&known)? {
            return Ok(Switch {
                in_use: false,
                undeleted: Vec::new(),
            });
        }
        let new = record.generation();
        check(&open_new(store, &new)?.path)?;
        generation::point_at(store, &new)?;
    }
    let undeleted = record.delete_old_keys(&lock);
    record.save(&lock)?;
    Ok(Switch {
        in_use: true,
        undeleted,
    })
}

/// The key lines, other than the one of the key in use, that a host of `store` can
/// have while a replacement runs.
pub fn other_lines(store: &Path) -> Result<Vec<String>> {
    let Some(record) = Replacement::read(store)? else {
        return Ok(Vec::new());
    };
    let _lock = KeyLock::take(store)?;
    let in_use = current_public_line(store)?;
    let in_use = in_use.as_deref().and_then(key_body);
    let new = record.generation().key_path(store);
    let mut lines: Vec<String> = record
        .old_bodies
        .iter()
        .map(|old| public_line(&old.body))
        .collect();
    if exists(&new)? {
        lines.push(public_line_of(&new)?);
    }
    lines.retain(|line| key_body(line) != in_use);
    Ok(lines)
}
