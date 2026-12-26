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
    check, current_key_path, current_public_line, exists, key_body, make_files, open,
    public_line_of, KeyLock, NewKey, PeerKey,
};
use crate::peer::{remove_descriptor, write_descriptor, PeerDescriptor};

mod record;
#[cfg(test)]
mod tests;

use record::{now, record_path, uses_peer_key, Known};
pub use record::{DamagedKeys, ForgottenHost, HostLines, OldBody, Replacement};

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
    /// Each host whose keys file a failed write can have damaged, with the file there that
    /// has the whole text.
    pub damaged: Vec<(String, String)>,
    /// Removed while it did not answer: no run reaches it, and it can still accept the
    /// old key.
    pub forgotten: Vec<String>,
    /// Each file of the peer store that does not read. It can be a host, so the
    /// replacement does not end before it reads.
    pub unread: Vec<String>,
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

/// Fails, with what to do, when the record of a replacement does not read. A flow that
/// needs the record at its end calls it before its first step.
pub fn ensure_it_reads(store: &Path) -> Result<()> {
    Replacement::read(store).map(|_| ()).with_context(|| {
        format!(
            "cannot read which hosts still have the old SSH key of Ralphy, so nothing changed. \
             Update Ralphy. If the file is damaged, delete {}, run `ralphy host replace-key`, \
             then run this command again",
            record_path(store).display()
        )
    })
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
    let has_a_line = record.hosts.values().any(|lines| lines.proven.is_some());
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
             {}, then run `ralphy host replace-key`: Ralphy makes another key",
            record_path(store).display()
        )
    })
}

/// A run starts its work on the host `id`.
pub fn is_tried(store: &Path, id: &str) -> Result<()> {
    change_host(store, id, |lines| lines.tried = now())
}

/// Whether the host `id` accepted a sign-in with the new key, now.
pub fn new_key_works(store: &Path, id: &str, works: bool) -> Result<()> {
    change_host(store, id, |lines| lines.proven = works.then(now))
}

/// A write of the keys file of the host `id` failed. The host is not done before a run finds
/// the file whole, or `ralphy host add` signs in to it again.
pub fn keys_file_is_damaged(store: &Path, id: &str, keys: &DamagedKeys) -> Result<()> {
    change_host(store, id, |lines| lines.damaged = Some(keys.clone()))
}

/// The host `id` has no old line.
pub fn old_line_is_gone(store: &Path, id: &str) -> Result<()> {
    change(store, |record| {
        record.drop_forgotten(id);
        if let Some(lines) = record.hosts.get_mut(id) {
            lines.old_line_removed = true;
            lines.damaged = None;
        }
        Ok(())
    })
}

/// Removes `host` from the store; it has no line of this computer.
pub fn remove_host(store: &Path, host: &PeerDescriptor) -> Result<()> {
    remove_with(store, host, |record| {
        record.drop_forgotten(&host.daemon_id);
        record.hosts.remove(&host.daemon_id);
        Ok(())
    })
}

/// Removes `host` from the store while it does not answer: its lines stay on it.
pub fn forget_host(store: &Path, host: &PeerDescriptor) -> Result<()> {
    remove_with(store, host, |record| {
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

/// Removes the descriptor of `host` and changes the record under one lock. A run that
/// works at the same time adds each host that has a descriptor, so between the two it
/// would put this one back.
fn remove_with(
    store: &Path,
    host: &PeerDescriptor,
    how: impl FnOnce(&mut Replacement) -> Result<()>,
) -> Result<()> {
    // With no key there is no replacement, and the lock would make the folder of the key.
    if Replacement::read(store)?.is_none() && current_key_path(store)?.is_none() {
        return remove_descriptor(store, &host.daemon_id);
    }
    let lock = KeyLock::take(store)?;
    let record = Replacement::read(store)?;
    remove_descriptor(store, &host.daemon_id)?;
    let Some(mut record) = record else {
        return Ok(());
    };
    how(&mut record)?;
    record.save(&lock)
}

/// Changes what the record has of the host `id`.
fn change_host(store: &Path, id: &str, how: impl FnOnce(&mut HostLines)) -> Result<()> {
    change(store, |record| {
        record.hosts.get_mut(id).map(how);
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
    let has_new_line = lines.as_ref().is_some_and(|lines| lines.proven.is_some());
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
    let mut lines: Vec<String> = record.old_bodies.iter().map(OldBody::public_line).collect();
    if exists(&new)? {
        lines.push(public_line_of(&new)?);
    }
    lines.retain(|line| key_body(line) != in_use);
    Ok(lines)
}
