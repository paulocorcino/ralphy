//! Restore (ADR-0092 D15): a version of an entry goes back to a file of the checkout, at the
//! entry's path or at another, only after the operator confirmed it, and over an existing
//! file only after a second confirmation. The file is owner-only, by the routine of
//! ADR-0072 D7, and the owner may run it only when the captured file had the execute bit.
//! An entry outside the checkout goes back to its own path only on a host that follows it.

use std::path::{Path, PathBuf};

use anyhow::Context;

use super::capture::read_capped;
use super::entries::{hash_of, ENTRY_LIMIT};
use super::keystore::KeyStore;
use super::outside;
use super::verbs::checkout_path;
use crate::confine::{confine, ConfineError};
use crate::fswrite::confine_upload_target;
use crate::owner_only::{write_owner_only, write_owner_only_executable};

/// What the operator said yes to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Confirmed {
    pub(crate) restore: bool,
    pub(crate) overwrite: bool,
}

/// A file that is at the target already.
pub(crate) struct Existing {
    /// At most [`ENTRY_LIMIT`] + 1 bytes of the file.
    pub(crate) content: Vec<u8>,
    pub(crate) size: u64,
}

impl Existing {
    /// Whether `content` holds the whole file: a file over the entry limit is not read whole.
    pub(crate) fn is_whole(&self) -> bool {
        self.size <= ENTRY_LIMIT && u64::try_from(self.content.len()).ok() == Some(self.size)
    }

    /// The hash of the whole file, when it was read whole.
    pub(crate) fn hash(&self) -> Option<String> {
        self.is_whole().then(|| hash_of(&self.content))
    }
}

/// What a restore did.
pub(crate) enum Restored {
    /// The operator has not confirmed the restore: nothing was written.
    AskFirst,
    /// A file is at the target and the operator has not confirmed the overwrite: nothing was
    /// written.
    AskOverwrite(Existing),
    /// The version is in the target file.
    Written,
}

/// Why a restore did not write; the error never names the content.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RestoreError {
    /// The target leads outside the checkout, through a link, or is a folder.
    #[error("the target is not a file of the checkout")]
    BadTarget,
    /// The target or its folder does not resolve inside the checkout.
    #[error(transparent)]
    Confined(#[from] ConfineError),
    #[error(transparent)]
    Disk(anyhow::Error),
}

/// A version whose bytes are `content` goes to the checkout file `target`, when the operator
/// `said` yes to each step. A target in `.git`, as spelled or as it resolves, is refused: the
/// path can come from a vault that another host wrote.
pub(crate) fn restore(
    checkout: &Path,
    target: &str,
    content: (&[u8], bool),
    said: Confirmed,
) -> Result<Restored, RestoreError> {
    if !said.restore {
        return Ok(Restored::AskFirst);
    }
    let target = checkout_path(target).ok_or(RestoreError::BadTarget)?;
    make_folders(checkout, &target)?;
    let file = confine_upload_target(checkout, &target).map_err(|e| {
        tracing::debug!(error = %e, "a restore target was refused");
        RestoreError::BadTarget
    })?;
    write_confirmed(&file, content, said)
}

/// The version goes back to `path`, the absolute path of an entry outside the checkout, only
/// when this host follows that path: a vault from another host can name any file here.
pub(crate) fn restore_outside(
    (keys, checkout): (&KeyStore, &Path),
    path: &str,
    content: (&[u8], bool),
    said: Confirmed,
) -> Result<Restored, RestoreError> {
    if !outside::follows(keys, checkout, path) {
        return Err(RestoreError::BadTarget);
    }
    if !said.restore {
        return Ok(Restored::AskFirst);
    }
    let file = Path::new(path);
    in_place(file)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("making the folder {}", folder.display()))
            .map_err(RestoreError::Disk)?;
    }
    in_place(file)?;
    write_confirmed(file, content, said)
}

/// Refuses a link swapped in after the add: the file at `file`, or the nearest folder above it
/// that exists, must resolve to itself, so the restore neither makes a folder, reads nor
/// writes through a link.
fn in_place(file: &Path) -> Result<(), RestoreError> {
    let at = nearest(file)?;
    let resolved = std::fs::canonicalize(at).map_err(|e| disk(e, at))?;
    if Path::new(&outside::plain(&resolved)) == at {
        Ok(())
    } else {
        Err(RestoreError::BadTarget)
    }
}

/// `file`, or the nearest folder above it, that is there: a link there counts, so it is checked.
fn nearest(file: &Path) -> Result<&Path, RestoreError> {
    for at in file.ancestors() {
        match std::fs::symlink_metadata(at) {
            Ok(_) => return Ok(at),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(disk(e, at)),
        }
    }
    Err(RestoreError::BadTarget)
}

/// Writes `content` to `file`, over a file there only when the operator said yes to that too.
fn write_confirmed(
    file: &Path,
    (content, executable): (&[u8], bool),
    said: Confirmed,
) -> Result<Restored, RestoreError> {
    if let Some(existing) = existing(file)? {
        if !said.overwrite {
            return Ok(Restored::AskOverwrite(existing));
        }
    }
    let written = if executable {
        write_owner_only_executable(file, content)
    } else {
        write_owner_only(file, content)
    };
    written.map_err(RestoreError::Disk)?;
    Ok(Restored::Written)
}

/// Makes the missing folders of `target`, below the deepest folder that exists. That folder
/// must resolve inside the checkout, so no folder is made through a link that leaves it.
fn make_folders(checkout: &Path, target: &str) -> Result<(), RestoreError> {
    let Some(parent) = Path::new(target).parent() else {
        return Ok(());
    };
    let mut there = parent;
    while std::fs::symlink_metadata(checkout.join(there)).is_err() {
        match there.parent() {
            Some(up) => there = up,
            None => return Err(RestoreError::BadTarget),
        }
    }
    if there == parent {
        return Ok(());
    }
    let rel = there.to_str().ok_or(RestoreError::BadTarget)?;
    let inside = confine(checkout, rel)?;
    let Ok(missing) = parent.strip_prefix(there) else {
        return Err(RestoreError::BadTarget);
    };
    let folder: PathBuf = inside.join(missing);
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("making the folder {}", folder.display()))
        .map_err(RestoreError::Disk)
}

/// The file at `file`, if one is there; a folder there is no target.
fn existing(file: &Path) -> Result<Option<Existing>, RestoreError> {
    let meta = match std::fs::metadata(file) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(disk(e, file)),
    };
    if !meta.is_file() {
        return Err(RestoreError::BadTarget);
    }
    let opened = std::fs::File::open(file).map_err(|e| disk(e, file))?;
    let content = read_capped(opened, meta.len()).map_err(|e| disk(e, file))?;
    Ok(Some(Existing {
        content,
        size: meta.len(),
    }))
}

fn disk(e: std::io::Error, file: &Path) -> RestoreError {
    RestoreError::Disk(anyhow::Error::new(e).context(format!("reading {}", file.display())))
}
