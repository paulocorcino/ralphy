//! The write of `settings.json`: whole, and one writer at a time.

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use ralphy_proc_util::shared_file::{lock_beside, rename_over};

use super::Settings;
use crate::Workspace;

impl Settings {
    /// Load the settings, change them with `change` and save them, while this
    /// process holds the lock file beside them, so two writers lose no change.
    /// Beside a link, the lock is the one of its target.
    /// `change` runs twice; when it fails, nothing is written.
    pub fn update(ws: &Workspace, change: impl Fn(&mut Settings) -> Result<()>) -> Result<()> {
        Self::update_with(ws, lock_beside, change)
    }

    fn update_with(
        ws: &Workspace,
        lock: impl FnOnce(&Path) -> Result<File>,
        change: impl Fn(&mut Settings) -> Result<()>,
    ) -> Result<()> {
        // A refused change leaves no file, not even the lock.
        change(&mut Settings::load(ws)?)?;
        let dir = ws.ralphy_dir();
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let _held = lock(&followed(&ws.settings_path())?)?;
        let mut settings = Settings::load(ws)?;
        change(&mut settings)?;
        settings.save(ws)
    }
}

/// Write `bytes` to a new file in the same folder, then rename it over `path`,
/// so a reader never sees a part of them. A link stays: its target is
/// replaced, or made when it does not exist. A read-only file is refused, and
/// the Unix mode is kept.
pub(super) fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let target = target_of(path)?;
    let mut next = target.clone().into_os_string();
    next.push(format!(".tmp-{}", std::process::id()));
    let next = PathBuf::from(next);
    let written = write_next(&next, &target, bytes)
        .and_then(|()| rename_over(&next, &target))
        .with_context(|| format!("writing {}", path.display()));
    if written.is_err() {
        if let Err(e) = fs::remove_file(&next) {
            tracing::debug!(path = %next.display(), error = %e, "could not remove the temp file");
        }
    }
    written
}

/// The file that a write of `path` replaces.
fn target_of(path: &Path) -> Result<PathBuf> {
    let target = followed(path)?;
    let read_only = fs::metadata(&target).is_ok_and(|m| m.permissions().readonly());
    ensure!(!read_only, "{} is read-only", target.display());
    Ok(target)
}

/// The end of the chain of links that starts at `path`. That file may not
/// exist yet, which is why this is not `fs::canonicalize`.
fn followed(path: &Path) -> Result<PathBuf> {
    /// The limit of Linux for one path.
    const MOST_LINKS: usize = 40;
    let mut target = path.to_path_buf();
    for _ in 0..=MOST_LINKS {
        let Ok(next) = fs::read_link(&target) else {
            return Ok(target);
        };
        // A relative link starts at the folder that holds it.
        target = target.parent().unwrap_or(Path::new("")).join(next);
    }
    bail!("{} is a link that has no end", path.display())
}

fn write_next(next: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = File::create(next)?;
    #[cfg(unix)]
    if let Ok(old) = fs::metadata(target) {
        file.set_permissions(old.permissions())?;
    }
    #[cfg(not(unix))]
    let _: &Path = target;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests;
