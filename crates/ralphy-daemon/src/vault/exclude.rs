//! The vault stays out of git (ADR-0092 D2): `/.ralphy.vault` in the `info/exclude` of the
//! repo, the local excludes file that git shares across worktrees and never commits. No file
//! of the repo changes, and no git command writes (ADR-0036).

use std::io::Write;
use std::path::Path;

use anyhow::Context;

use super::verbs::read_optional;
use super::FILE_NAME;

/// The exclude line of the vault file: only the file at the root of the checkout.
const LINE: &str = "/.ralphy.vault";

/// Adds the exclude line of the vault to the repo of `checkout`, once, unless git already
/// ignores the vault file. A failure is logged: the vault works without the line.
pub(super) fn keep_out_of_git(checkout: &Path) {
    if let Err(e) = add_line(checkout) {
        tracing::warn!(
            error = format!("{e:#}"),
            "the vault file was not added to info/exclude"
        );
    }
}

fn add_line(checkout: &Path) -> anyhow::Result<()> {
    let Some(git_dir) = ralphy_git_read::git_dir(checkout) else {
        tracing::debug!("{} is not a git checkout", checkout.display());
        return Ok(());
    };
    if ralphy_git_read::is_ignored(checkout, Path::new(FILE_NAME))? {
        return Ok(());
    }
    let common = ralphy_git_read::common_dir(&git_dir)
        .with_context(|| format!("reading the commondir of {}", git_dir.display()))?;
    let info = common.join("info");
    let path = info.join("exclude");
    let old = read_optional(&path)?.unwrap_or_default();
    let has = old
        .split(|&b| b == b'\n')
        .any(|line| line.trim_ascii() == LINE.as_bytes());
    if has {
        return Ok(());
    }
    std::fs::create_dir_all(&info).with_context(|| format!("creating {}", info.display()))?;
    append_line(&path, &old, LINE.as_bytes())
}

/// Appends `line` to the text file at `path`, whose bytes are `old`, with the file's own line
/// ending. Every other byte of the file, and a link the file is, stays as it was.
pub(in crate::vault) fn append_line(path: &Path, old: &[u8], line: &[u8]) -> anyhow::Result<()> {
    let newline: &[u8] = if old.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let mut added = Vec::new();
    if !old.is_empty() && !old.ends_with(b"\n") {
        added.extend_from_slice(newline);
    }
    added.extend_from_slice(line);
    added.extend_from_slice(newline);
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .and_then(|mut file| file.write_all(&added))
        .with_context(|| format!("appending to {}", path.display()))
}
