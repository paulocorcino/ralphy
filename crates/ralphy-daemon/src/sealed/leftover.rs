//! The temporary files that a write of a secret left when its process was killed. An older
//! version wrote the secret in clear there, so a copy of the store would still open it. The
//! settings files that held a secret have the same leftovers.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};

use super::lock::StoreLock;
use super::secret;
use super::settings::TokenInSettings;

/// An older version of Ralphy holds no lock: a younger file can be a write that still runs.
const MIN_AGE: Duration = Duration::from_secs(60);

/// Deletes each leftover beside the secrets of the store of `lock` and beside the settings files
/// of `places`, and says which it could not. The content is never read.
pub(super) fn sweep(lock: &StoreLock<'_>, places: &[TokenInSettings]) -> Vec<anyhow::Error> {
    let store = lock.store();
    let held_a_secret = |path: &Path| {
        secret::is_a_file_of(store, path)
            || secret::is_a_peer_descriptor(store, path)
            || places.iter().any(|p| store.join(p.file.as_ref()) == path)
    };
    let mut undone = Vec::new();
    for folder in [
        store.to_path_buf(),
        store.join("vaults"),
        store.join("cloud-storage"),
        store.join("peers"),
        store.join("ssh"),
    ] {
        if let Err(e) = sweep_folder(&held_a_secret, &folder, &mut undone) {
            undone.push(e);
        }
    }
    undone
}

fn sweep_folder(
    held_a_secret: &dyn Fn(&Path) -> bool,
    folder: &Path,
    undone: &mut Vec<anyhow::Error>,
) -> Result<()> {
    let Some(listing) = super::list_if_present(folder)? else {
        return Ok(());
    };
    for item in listing {
        let item = item.with_context(|| format!("listing {}", folder.display()))?;
        if let Err(e) = sweep_file(held_a_secret, &item) {
            undone.push(e);
        }
    }
    Ok(())
}

fn sweep_file(held_a_secret: &dyn Fn(&Path) -> bool, item: &std::fs::DirEntry) -> Result<()> {
    let path = item.path();
    let name = item.file_name();
    let Some(written) = name.to_str().and_then(name_written) else {
        return Ok(());
    };
    if !held_a_secret(&path.with_file_name(written)) || !is_old_file(item, MIN_AGE) {
        return Ok(());
    }
    std::fs::remove_file(&path)
        .with_context(|| format!("deleting the leftover file {}", path.display()))
}

/// The file name that the write behind the temporary file `name` was for:
/// `<file>.tmp-<digits>-<digits>`, as `owner_only::temp_sibling` makes it.
fn name_written(name: &str) -> Option<&str> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (file, rest) = name.rsplit_once(".tmp-")?;
    let (pid, count) = rest.split_once('-')?;
    (digits(pid) && digits(count)).then_some(file)
}

/// Whether `item` is a regular file, not a link, older than `min`. One whose age does not read
/// stays for the next start.
fn is_old_file(item: &std::fs::DirEntry, min: Duration) -> bool {
    item.metadata().is_ok_and(|found| {
        let age = found.modified().ok().and_then(|at| at.elapsed().ok());
        found.is_file() && age.is_some_and(|age| age > min)
    })
}

#[cfg(test)]
mod tests;
