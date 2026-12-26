//! The sync of a folder: after a power failure, a file must not name a store key that the disk
//! does not have.

use std::path::Path;

#[cfg(unix)]
use anyhow::Context;
use anyhow::Result;

/// Puts the renames in `folder` on the disk, before a write that needs them there. No test sees a
/// call that is missing: only a power failure shows it.
#[cfg(unix)]
pub(super) fn sync_folder(folder: &Path) -> Result<()> {
    use std::io::ErrorKind;
    match std::fs::File::open(folder).and_then(|open| open.sync_all()) {
        Ok(()) => Ok(()),
        // The folder does not exist, or its file system has no sync of a folder.
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::NotFound | ErrorKind::InvalidInput | ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("syncing {}", folder.display())),
    }
}

/// NTFS keeps the order of its renames in its journal, and Windows gives no sync of a folder.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "one signature across systems: the unix arm can fail"
)]
pub(super) fn sync_folder(_folder: &Path) -> Result<()> {
    Ok(())
}
