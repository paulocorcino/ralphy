//! The write of a vault file: a synced sibling file renamed over it, when the vault still
//! holds what was read.

use std::path::Path;

use anyhow::{bail, Context};

/// Replaces `path` with `bytes` when it still holds `loaded`: they go to a synced sibling file
/// that is then renamed over it, so a reader never sees half a vault.
pub(crate) fn replace(path: &Path, loaded: &[u8], bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = crate::owner_only::temp_sibling(path)?;
    let written = std::fs::File::create_new(&tmp)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .with_context(|| format!("writing {}", tmp.display()))
        .and_then(|()| still_holds(path, loaded))
        .and_then(|()| {
            std::fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))
        });
    if written.is_err() {
        if let Err(rm) = std::fs::remove_file(&tmp) {
            tracing::warn!(error = %rm, "could not remove {}", tmp.display());
        }
    }
    written
}

/// Fails when `path` no longer holds `loaded`: another process, such as a `git pull`, replaced
/// the vault since it was read. The write is dropped; the next nudge or scan reads the new body.
fn still_holds(path: &Path, loaded: &[u8]) -> anyhow::Result<()> {
    let now = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    if now != loaded {
        bail!(
            "{} changed on the disk; this write is dropped",
            path.display()
        );
    }
    Ok(())
}
