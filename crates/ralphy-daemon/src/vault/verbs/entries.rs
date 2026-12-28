//! `vault.list`, `vault.add`, `vault.remove` and `vault.ignore` (ADR-0092 D3, D8, D9): the files
//! of a checkout that the vault keeps. A reply names paths, states, times and sizes, never
//! content (D14). Git facts come from `ralphy-git-read` (ADR-0069); no git command runs here.
//! `vault.add` takes a file outside the checkout by its absolute path; the access rule keeps
//! that add for the operator.

use std::path::Path;

use serde_json::{json, Value};

use super::super::body::{Anchor, Body};
use super::super::capture::{self, BodyError, FileNow, ReadError};
use super::super::entries::{self, Captured, EntryError};
use super::super::exclude::append_line;
use super::super::keystore::KeyStore;
use super::super::outside;
use super::super::FILE_NAME;
use super::open::{failed, read_optional, refusal};
use super::Refusal;
use crate::DaemonFailure;

type Reply = Result<Value, Refusal>;

/// The entries of the open vault, with what git does wrong with them.
pub(super) fn list(checkout: &Path, keys: &KeyStore) -> Reply {
    let body = capture::read_open(checkout, keys).map_err(|e| body_refusal(&e))?;
    Ok(listing(checkout, &body))
}

/// Adds the file at the payload's `path`, of the checkout or outside it, to the vault, or
/// captures it when the vault already keeps it, and follows it from now on.
pub(super) fn add(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let (path, anchor, file) = file_to_add(checkout, entry_path(payload)?)?;
    let time = capture::now();
    let (body, added) = capture::change(checkout, keys, |body| match anchor {
        Anchor::Checkout => entries::add(body, &path, file.snapshot(&time)),
        Anchor::Absolute => outside::add(body, &path, file.snapshot(&time)),
    })
    .map_err(|e| body_refusal(&e))?;
    if let Captured::Recorded { dropped } = added.map_err(entry_refusal)? {
        capture::add_dropped(checkout, dropped);
    }
    if anchor == Anchor::Absolute {
        outside::keep_following(keys, checkout, &path)
            .map_err(|e| failed("keeping the list of outside files", &e))?;
    }
    tracing::info!(
        path,
        size = file.content.len(),
        "a file was added to the vault"
    );
    capture::follow_running(checkout);
    Ok(listing(checkout, &body))
}

/// The entry path, its anchor and the file to add for `path`. An outside path is resolved
/// through its links; one that leads into the checkout is added as a checkout path.
fn file_to_add(checkout: &Path, path: String) -> Result<(String, Anchor, FileNow), Refusal> {
    if !outside::is_outside(&path) {
        let file = capture::read_entry(checkout, &path).map_err(read_refusal)?;
        return Ok((path, Anchor::Checkout, file));
    }
    let resolved = outside::resolve(&path).map_err(read_refusal)?;
    if let Some(inside) = outside::inside(checkout, &resolved).map_err(read_refusal)? {
        let rel = checkout_path(&inside).ok_or_else(|| DaemonFailure::VaultBadPath.failure(&[]))?;
        return file_to_add(checkout, rel);
    }
    let file = outside::read(&resolved).map_err(read_refusal)?;
    Ok((resolved, Anchor::Absolute, file))
}

/// Takes the entry at the payload's `path` out of the vault; the file on the disk stays.
pub(super) fn remove(checkout: &Path, keys: &KeyStore, payload: &Value) -> Reply {
    let path = entry_path(payload)?;
    let (body, removed) = capture::change(checkout, keys, |body| entries::remove(body, &path))
        .map_err(|e| body_refusal(&e))?;
    if !removed {
        return Err(DaemonFailure::VaultNoEntry.failure(&[]));
    }
    if outside::is_outside(&path) {
        outside::stop_following(keys, checkout, &path)
            .map_err(|e| failed("keeping the list of outside files", &e))?;
    }
    capture::forget(checkout, &path);
    capture::follow_running(checkout);
    Ok(listing(checkout, &body))
}

/// Adds the payload's `path` to the `.gitignore` of the checkout, once. The bytes are written
/// in the working tree; no git command runs. `tracked` says that git still tracks the file,
/// which `.gitignore` does not change.
pub(super) fn ignore(checkout: &Path, payload: &Value) -> Reply {
    let path = checkout_path(raw_path(payload)?)
        .ok_or_else(|| DaemonFailure::VaultBadPath.failure(&[]))?;
    let file = own_gitignore(checkout)?;
    let old = read_optional(&file)
        .map_err(|e| failed("reading .gitignore", &e))?
        .unwrap_or_default();
    let line = ignore_line(&path);
    let has = old
        .split(|&b| b == b'\n')
        .any(|l| l.strip_suffix(b"\r").unwrap_or(l) == line.as_bytes());
    if !has {
        append_line(&file, &old, line.as_bytes()).map_err(|e| failed("writing .gitignore", &e))?;
    }
    let tracked = git_says(
        "the ignored file is tracked",
        ralphy_git_read::is_tracked(checkout, Path::new(&path)),
    );
    Ok(json!({ "status": "ok", "ignored": path, "tracked": tracked }))
}

/// The `.gitignore` of the checkout. A repo can ship it as a link: one that leaves the checkout
/// is refused, so no line lands in a file outside it.
fn own_gitignore(checkout: &Path) -> Result<std::path::PathBuf, Refusal> {
    let file = checkout.join(".gitignore");
    if std::fs::symlink_metadata(&file).is_err() {
        return Ok(file);
    }
    crate::confine::confine(checkout, ".gitignore")
        .map_err(|_outside| DaemonFailure::VaultBadPath.failure(&[]))
}

/// The answer of a git read; a read that failed is logged and is no warning.
fn git_says(what: &str, answer: anyhow::Result<bool>) -> bool {
    answer.unwrap_or_else(|e| {
        tracing::warn!(error = format!("{e:#}"), "could not read whether {what}");
        false
    })
}

/// The reply of an entry verb: every entry with its state and its last version.
fn listing(checkout: &Path, body: &Body) -> Value {
    let entries: Vec<Value> = body
        .entries
        .iter()
        .map(|entry| {
            let last = entry.versions.last();
            json!({
                "path": entry.path,
                "state": entry.state,
                "last": last.map(|v| &v.time),
                "size": last.map(|v| v.size),
            })
        })
        .collect();
    let warnings = tracked_warnings(checkout, body);
    json!({
        "status": "ok",
        "entries": entries,
        "dropped": capture::dropped(checkout),
        "warnings": warnings,
    })
}

/// One warning per entry that git tracks: its content is in the history in clear text.
fn tracked_warnings(checkout: &Path, body: &Body) -> Vec<Value> {
    let in_checkout = body.entries.iter().filter(|e| e.anchor == Anchor::Checkout);
    in_checkout
        .filter(|e| {
            let answer = ralphy_git_read::is_tracked(checkout, Path::new(&e.path));
            git_says("a file of the vault is tracked", answer)
        })
        .map(|e| json!({ "kind": "tracked", "path": e.path }))
        .collect()
}

/// The payload's `path`, by the rule of [`checkout_path`] or of an outside path.
pub(super) fn entry_path(payload: &Value) -> Result<String, Refusal> {
    let raw = raw_path(payload)?;
    checkout_path(raw)
        .or_else(|| outside::outside_path(raw).map(str::to_owned))
        .ok_or_else(|| DaemonFailure::VaultBadPath.failure(&[]))
}

fn raw_path(payload: &Value) -> Result<&str, Refusal> {
    payload
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| DaemonFailure::VaultBadOptions.failure(&[]))
}

/// `raw` relative to the checkout and joined with `/`, or `None` for a path that leaves the
/// checkout, names the vault file, has a control character, or has a `.git` folder in it.
pub(in crate::vault) fn checkout_path(raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if raw.starts_with(['/', '\\']) || raw.contains(char::is_control) || !is_entry_path(&parts) {
        return None;
    }
    Some(parts.join("/"))
}

fn is_entry_path(parts: &[&str]) -> bool {
    let climbs = parts.iter().any(|part| *part == ".." || part.contains(':'));
    let in_git = parts.iter().any(|part| opens_as(part, ".git"));
    let vault_file = matches!(parts, [only] if opens_as(only, FILE_NAME));
    !climbs && !in_git && !vault_file && !parts.is_empty()
}

/// Whether Windows opens `part` as `name`: it ignores case and trailing dots and spaces, so
/// `.GIT` and `.git.` are `.git`.
pub(in crate::vault) fn opens_as(part: &str, name: &str) -> bool {
    part.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(name)
}

fn read_refusal(e: ReadError) -> Refusal {
    match e {
        ReadError::Escape => DaemonFailure::VaultBadPath.failure(&[]),
        ReadError::Missing | ReadError::NotAFile => DaemonFailure::VaultNotAFile.failure(&[]),
        ReadError::Io(e) => failed("reading the file", &anyhow::Error::new(e)),
    }
}

/// The `.gitignore` line that matches exactly `path` from the checkout root.
fn ignore_line(path: &str) -> String {
    let mut line = String::from("/");
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | '!' | '#') {
            line.push('\\');
        }
        line.push(c);
    }
    if line.ends_with(' ') {
        line.pop();
        line.push_str("\\ ");
    }
    line
}

pub(super) fn body_refusal(e: &BodyError) -> Refusal {
    match e {
        BodyError::Missing => DaemonFailure::VaultMissing.failure(&[]),
        BodyError::Closed => DaemonFailure::VaultClosed.failure(&[]),
        BodyError::Unreadable(e) => refusal(e),
        BodyError::Disk(e) => failed("reading or writing the vault", e),
        BodyError::Changed | BodyError::Gone => DaemonFailure::VaultChanged.failure(&[]),
    }
}

pub(super) fn entry_refusal(e: EntryError) -> Refusal {
    match e {
        EntryError::TooLarge => DaemonFailure::VaultEntryTooLarge.failure(&[]),
        EntryError::VaultFull => DaemonFailure::VaultIsFull.failure(&[]),
        EntryError::NoEntry => DaemonFailure::VaultNoEntry.failure(&[]),
    }
}
