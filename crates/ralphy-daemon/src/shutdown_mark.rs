//! The mark that a shutdown of Windows ended the daemon of a store. The daemon
//! leaves it and its next start removes it; while it is there, the tray starts
//! the daemon again (ADR-0083 amendment 2026-12-28 (3), ADR-0097 D5).

use std::path::{Path, PathBuf};

#[cfg(any(windows, test))]
use anyhow::{Context, Result};

fn path_in(store: &Path) -> PathBuf {
    store.join("ended-by-shutdown")
}

#[cfg(any(windows, test))]
pub(crate) fn set_in(store: &Path) -> Result<()> {
    let path = path_in(store);
    std::fs::write(&path, "").with_context(|| format!("writing {}", path.display()))
}

/// Whether a shutdown ended the last daemon of `store`.
pub fn is_set_in(store: &Path) -> bool {
    path_in(store).is_file()
}

/// Remove the mark; one that is not there is removed already.
pub(crate) fn clear_in(store: &Path) {
    let path = path_in(store);
    match std::fs::remove_file(&path) {
        Ok(()) => tracing::info!("a shutdown of Windows ended the last daemon"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("could not remove {}: {e}", path.display()),
    }
}
