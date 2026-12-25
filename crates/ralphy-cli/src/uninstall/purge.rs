//! The purge of `ralphy uninstall`: whether Ralphy's own folder may be deleted, the question, and
//! the deletion.

use std::io::{IsTerminal, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};

/// Files only the daemon writes in its store. A folder with none of them is
/// not Ralphy's folder, whatever `RALPHY_DAEMON_DIR` says.
const STORE_MARKERS: [&str; 5] = [
    "daemon.toml",
    "daemon-token",
    "repos.toml",
    "daemon.log",
    "peers",
];

/// A path as Windows compares it: without case. Other systems compare it as
/// it is.
fn same_path_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.trim_end_matches(std::path::is_separator);
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_owned()
    }
}

/// Whether `inner` is `outer` or a folder inside it, compared component by
/// component.
fn is_within(inner: &Path, outer: &Path) -> bool {
    let inner = same_path_key(inner);
    let outer = same_path_key(outer);
    inner == outer
        || inner
            .strip_prefix(&outer)
            .is_some_and(|rest| rest.starts_with(std::path::is_separator))
}

/// Why `store` must not be deleted as Ralphy's folder, or `None`. Paths are
/// canonical. A `RALPHY_DAEMON_DIR` set by mistake could name a root, the home
/// folder or a folder above it, a project, or a project's own `.ralphy/`,
/// which holds that project's runs. The default store is accepted even when
/// the home folder is a git repository.
fn purge_refusal(
    store: &Path,
    home: Option<&Path>,
    default_store: Option<&Path>,
) -> Option<&'static str> {
    let Some(parent) = store.parent() else {
        return Some("it is the root of a drive");
    };
    if !store.is_absolute() || parent.as_os_str().is_empty() {
        return Some("it is a relative path");
    }
    if home.is_some_and(|h| is_within(h, store)) {
        return Some("it is the home folder or a folder above it");
    }
    if store.join(".git").exists() {
        return Some("it is a project");
    }
    let is_default = default_store.is_some_and(|d| same_path_key(d) == same_path_key(store));
    if !is_default && parent.join(".git").exists() {
        return Some("it is the `.ralphy` folder of a project");
    }
    if !STORE_MARKERS.iter().any(|m| store.join(m).exists()) {
        return Some("it holds none of the files the daemon writes");
    }
    None
}

/// Whether the store may go and the operator wants it gone: the refusals,
/// then the folder and its size, then the question unless `yes`.
pub(super) fn purge_wanted(store: &Path, yes: bool) -> Result<bool> {
    if !store.exists() {
        outln!("Ralphy's folder {} does not exist.", store.display());
        return Ok(false);
    }
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let home = directories::BaseDirs::new().map(|b| canonical(b.home_dir()));
    let default_store = home.as_ref().map(|h| canonical(&h.join(".ralphy")));
    let refusal = purge_refusal(&canonical(store), home.as_deref(), default_store.as_deref());
    if let Some(why) = refusal {
        bail!("will not delete {}: {why}", store.display());
    }
    outln!(
        "This deletes {} ({}): the daemon settings, its access token, the peers and the logs.",
        store.display(),
        readable_size(folder_size(store))
    );
    if !yes && !confirmed()? {
        outln!("Kept {}.", store.display());
        return Ok(false);
    }
    Ok(true)
}

pub(super) fn delete_store(store: &Path) -> Result<()> {
    delete_store_after(store, ralphy_daemon::sealed::forget_store_key)
}

/// Deletes `store` after `forget_key`, which reads in the files of the store what the system
/// keeps of its store key. A failure there does not keep the store.
fn delete_store_after(store: &Path, forget_key: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    if let Err(e) = forget_key(store) {
        eoutln!(
            "warning: the store key stays in the login keychain ({e:#}); delete its item in \
             Keychain Access"
        );
    }
    remove_old_telegram_config(store)?;
    std::fs::remove_dir_all(store).with_context(|| format!("deleting {}", store.display()))?;
    outln!("Deleted {}.", store.display());
    Ok(())
}

/// The Telegram config of the operator's store also has an old copy outside
/// it, which a later start would copy back. It goes with the store.
fn remove_old_telegram_config(store: &Path) -> Result<()> {
    let old = ralphy_telegram::config::legacy_path()?;
    let operator_store = ralphy_daemon::auth::os_default_store();
    if ralphy_daemon::telegram_state::legacy::remove_legacy(store, &old, operator_store.as_deref())?
    {
        outln!("Deleted the old Telegram settings {}.", old.display());
    }
    Ok(())
}

fn confirmed() -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("there is no terminal to ask in: run `ralphy uninstall --purge --yes` to delete it");
    }
    out!("Delete it? [y/N] ");
    std::io::stdout().flush().context("writing the question")?;
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .context("reading the answer")?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes"))
}

/// The bytes of every file under `dir`. A file that cannot be read counts as
/// zero: the number only tells the operator what goes.
fn folder_size(dir: &Path) -> u64 {
    let Ok(read) = std::fs::read_dir(dir) else {
        return 0;
    };
    read.filter_map(Result::ok)
        .map(|entry| match entry.file_type() {
            Ok(t) if t.is_dir() => folder_size(&entry.path()),
            Ok(t) if t.is_file() => entry.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a figure shown with one decimal; a loss above 2^53 is far below it"
)]
fn readable_size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes < MB {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    }
}

#[cfg(test)]
mod tests;
