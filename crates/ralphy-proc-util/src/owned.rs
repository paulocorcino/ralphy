//! The folders that Ralphy owns for one vendor: where they are, and how a file
//! in them is written while a console reads it.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The folder `name` in the Ralphy folder, as an absolute path. The Ralphy
/// folder is `daemon_dir` (`RALPHY_DAEMON_DIR`), else `.ralphy` in `home`.
pub(crate) fn folder(
    daemon_dir: Option<OsString>,
    home: Option<PathBuf>,
    name: &str,
) -> Result<PathBuf> {
    let ralphy = match daemon_dir {
        Some(dir) => PathBuf::from(dir),
        None => home
            .context("could not find your home folder for the Ralphy folder")?
            .join(".ralphy"),
    };
    let owned = ralphy.join(name);
    std::path::absolute(&owned)
        .with_context(|| format!("could not make {} an absolute path", owned.display()))
}

/// Write `text` to `path` only when the file differs, so a console that is
/// open does not see the file change. The text goes to a file next to it
/// first, so the vendor never reads half a file.
pub(crate) fn write_if_changed(path: &Path, text: &str) -> Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let folder = path
        .parent()
        .with_context(|| format!("{} has no folder", path.display()))?;
    let mut next = tempfile::NamedTempFile::new_in(folder)
        .with_context(|| format!("creating a file in {}", folder.display()))?;
    next.write_all(text.as_bytes())
        .with_context(|| format!("writing the next {}", path.display()))?;
    next.persist(path)
        .with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}
