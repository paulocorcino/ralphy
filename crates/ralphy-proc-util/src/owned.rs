//! Where a home folder that Ralphy owns for one vendor lives.

use std::ffi::OsString;
use std::path::PathBuf;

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
