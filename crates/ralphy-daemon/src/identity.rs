//! The daemon's identity store (docs/adr/0032 §8): a mint-once `daemon_id`, an
//! operator-chosen `name`, and a cosmetic `avatar`, persisted in the global
//! store (`<home>/.ralphy/daemon.toml`) — never under a repo-local `.ralphy/`.
//!
//! Pure sync: mint, persist, and validate live here; the async routes in
//! `routes/` read a loaded [`Identity`] but never touch this module's I/O on the
//! request path. The store API is path-explicit so tests pass a temp path and
//! never mutate the process-global env (the `RALPHY_*_DIR` env-race trap).

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_proc_util::shared_file::{lock_beside_within, LOCK_LIMIT};
use serde::{Deserialize, Serialize};
use ulid::Ulid;

mod live;
pub(crate) use live::LiveIdentity;

/// The daemon's persisted identity. `id` is minted exactly once and survives
/// every rename or avatar change (mint-once); `name`/`avatar` are mutable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub id: Ulid,
    pub name: String,
    pub avatar: String,
}

/// The cosmetic avatar pool (ADR-0032 §8): picked by number from this list, not
/// entered as a raw emoji. Non-unique, presented 1-indexed to the operator.
pub const AVATARS: &[&str] = &[
    "🐙", "🐺", "🦊", "🦉", "🦅", "🐝", "🦫", "🦈", "🐢", "🐉", "🦂", "🦭",
];

/// The avatar at 1-indexed position `n`, or `None` when out of range (`n == 0`
/// or past the list). The operator picks by the number shown, which starts at 1.
pub fn avatar_by_number(n: usize) -> Option<&'static str> {
    if n == 0 {
        return None;
    }
    AVATARS.get(n - 1).copied()
}

/// The status line "avatar name" (e.g. "🐙 anvil") shown by `ralphy daemon
/// status` and the page header.
pub fn format_status_line(id: &Identity) -> String {
    format!("{} {}", id.avatar, id.name)
}

/// Names reserved because they collide with Ralphy's command vocabulary
/// (ADR-0032 §6/§8 + CONTEXT.md): a daemon name must stay unambiguous to the
/// models that parse the vocabulary. Indicative — the dispatcher slice may
/// re-home this list to a single authoritative source (see plan Caveats).
pub const RESERVED: &[&str] = &[
    "run",
    "triage",
    "queue",
    "status",
    "session",
    "sessions",
    "open",
    "close",
    "reattach",
    "list",
    "add",
    "remove",
    "forge",
    "issue",
    "thread",
    "label",
    "branch",
    "daemon",
    "install",
    "uninstall",
    "enroll",
    "console",
    "setup",
];

/// The most characters a daemon name has: the menu of computers and the other
/// computers show it whole.
pub const NAME_MAX: usize = 32;

/// Why a proposed daemon name was refused, each carrying an operator-facing
/// message via `Display`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    #[error("name must not be empty")]
    Empty,
    #[error("name may only contain lowercase letters, digits, and hyphens")]
    InvalidChars,
    #[error("name may have at most {NAME_MAX} characters")]
    TooLong,
    #[error("name must not start or end with a hyphen, or have two hyphens in a row")]
    Hyphens,
    #[error(
        "'{0}' is reserved (it collides with Ralphy's command vocabulary) — pick another name"
    )]
    Reserved(String),
}

/// Normalize and validate a proposed name: trim, lowercase, then reject a
/// name of the wrong shape (`shape_error`) or a match against [`RESERVED`].
/// On success returns the canonical (lowercase) form.
pub fn validate_name(raw: &str) -> std::result::Result<String, NameError> {
    let normalized = raw.trim().to_ascii_lowercase();
    if let Some(e) = shape_error(&normalized) {
        return Err(e);
    }
    if let Some(term) = RESERVED.iter().find(|r| normalized.eq_ignore_ascii_case(r)) {
        return Err(NameError::Reserved((*term).to_owned()));
    }
    Ok(normalized)
}

/// Why `name` does not have the shape of a daemon name: empty, a char outside
/// `[a-z0-9-]`, over [`NAME_MAX`], or a hyphen at an end or next to another.
fn shape_error(name: &str) -> Option<NameError> {
    if name.is_empty() {
        return Some(NameError::Empty);
    }
    if !name.chars().all(is_name_char) {
        return Some(NameError::InvalidChars);
    }
    if name.len() > NAME_MAX {
        return Some(NameError::TooLong);
    }
    let bad_hyphen = name.starts_with('-') || name.ends_with('-') || name.contains("--");
    bad_hyphen.then_some(NameError::Hyphens)
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
}

/// Suggest a default name from the machine's hostname: the segment before the
/// first `.`, lowercased and stripped to `[a-z0-9-]`. Falls back to `"ralphy"`
/// when the result is empty or itself reserved.
pub fn suggest_name(hostname: &str) -> String {
    let stem = name_stem(hostname);
    if stem.is_empty() || RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        return "ralphy".to_owned();
    }
    stem
}

/// The part of a machine or account name that a daemon name may hold: the
/// segment before the first `.`, lowercased, stripped to `[a-z0-9-]`, with
/// no hyphen at an end or next to another, and cut to [`NAME_MAX`].
fn name_stem(raw: &str) -> String {
    let kept: String = raw
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .chars()
        .filter(|c| is_name_char(*c))
        .collect();
    let joined = kept
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    with_suffix(&joined, "")
}

/// `base` cut so that `base` and `suffix` fit in [`NAME_MAX`], then `suffix`.
fn with_suffix(base: &str, suffix: &str) -> String {
    let room = NAME_MAX.saturating_sub(suffix.len());
    let cut: String = base.chars().take(room).collect();
    format!("{}{suffix}", cut.trim_end_matches('-'))
}

/// The name a host daemon gets when the operator gives none: `host-user`, or
/// `host` alone when the user is empty. When the result is taken (ignoring
/// case) or not valid, `-2`, `-3` and so on are tried until one is free.
/// `None` when the host part is empty or no suffix up to `-99` is free.
pub fn default_name(host: &str, user: Option<&str>, taken: &[String]) -> Option<String> {
    let host = name_stem(host);
    let user = name_stem(user.unwrap_or(""));
    let base = match (host.is_empty(), user.is_empty()) {
        (true, _) => return None,
        (false, true) => host,
        (false, false) => format!("{host}-{user}"),
    };
    let free = |n: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if let Ok(n) = validate_name(&with_suffix(&base, "")) {
        if free(&n) {
            return Some(n);
        }
    }
    (2..=99).find_map(|i| {
        validate_name(&with_suffix(&base, &format!("-{i}")))
            .ok()
            .filter(|n| free(n))
    })
}

/// The keys of `daemon.toml` that [`Identity`] owns; [`save_to`] keeps every other key.
const IDENTITY_KEYS: [&str; 3] = ["id", "name", "avatar"];

/// Holds the lock of the `daemon.toml` at `path` from the read to the write
/// of a change, against the threads of the daemon and the commands that write
/// the same file. It is not reentrant: the writers here and in `listen` take
/// it once each.
pub(crate) fn lock_table(path: &Path) -> Result<File> {
    if let Some(parent) = path.parent() {
        crate::owner_only::create_owner_only_dir(parent)?;
    }
    let limit = if cfg!(test) {
        Duration::from_millis(200)
    } else {
        LOCK_LIMIT
    };
    lock_beside_within(path, limit)
}

/// The `daemon.toml` at `path` as a table, or `Ok(None)` when it does not exist.
pub(crate) fn load_table(path: &Path) -> Result<Option<toml::Table>> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let table =
                toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
            Ok(Some(table))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Load an [`Identity`] from `path`, or `Ok(None)` when the file or its `id` key
/// does not exist yet (an un-baptized daemon, perhaps with a stored port).
pub fn load_from(path: &Path) -> Result<Option<Identity>> {
    let Some(table) = load_table(path)? else {
        return Ok(None);
    };
    if !table.contains_key("id") {
        return Ok(None);
    }
    let id = table
        .try_into()
        .with_context(|| format!("parsing {}", path.display()))?;
    Ok(Some(id))
}

/// Write `id` to `path` owner-only, creating the parent directory. The keys of
/// the file that `id` does not own, such as `port`, are kept.
pub fn save_to(id: &Identity, path: &Path) -> Result<()> {
    let _held = lock_table(path)?;
    write_locked(id, path)
}

/// [`save_to`] for a caller that holds the lock of [`lock_table`].
fn write_locked(id: &Identity, path: &Path) -> Result<()> {
    let mut text = toml::to_string_pretty(id).context("serializing daemon identity")?;
    let mut others = load_table(path)?.unwrap_or_default();
    others.retain(|key, _| !IDENTITY_KEYS.contains(&key));
    if !others.is_empty() {
        text.push_str(&toml::to_string_pretty(&others).context("serializing daemon.toml")?);
    }
    crate::owner_only::write_owner_only(path, text.as_bytes())
}

/// Baptize (or re-baptize) the daemon at `path`: mint-once semantics. Any
/// existing file's `id` is KEPT (a new ULID is minted only when none exists);
/// `name`/`avatar` are overwritten; the result is saved and returned. A rename
/// or avatar change never re-mints the `id`.
pub fn baptize(path: &Path, name: String, avatar: String) -> Result<Identity> {
    baptize_with(path, lock_table, |stored| Identity {
        id: stored.map_or_else(Ulid::new, |stored| stored.id),
        name,
        avatar,
    })
}

/// [`baptize`] for a daemon with no identity: a stored one is kept whole.
pub(crate) fn baptize_new(path: &Path, name: String, avatar: String) -> Result<Identity> {
    baptize_with(path, lock_table, |stored| {
        let id = Ulid::new();
        stored.unwrap_or(Identity { id, name, avatar })
    })
}

/// Save the identity that `make` gives for the stored one, read once `lock` is held.
fn baptize_with(
    path: &Path,
    lock: impl FnOnce(&Path) -> Result<File>,
    make: impl FnOnce(Option<Identity>) -> Identity,
) -> Result<Identity> {
    let _held = lock(path)?;
    let identity = make(load_from(path)?);
    write_locked(&identity, path)?;
    Ok(identity)
}

/// The production path of `daemon.toml`: `$RALPHY_DAEMON_DIR` when set (tests
/// point it at a temp dir), else `<home>/.ralphy/daemon.toml` — the same global
/// store root as `events.toml`, never a repo-local `.ralphy/`.
pub fn daemon_toml_path() -> Result<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    daemon_toml_path_for(std::env::var_os("RALPHY_DAEMON_DIR"), home)
}

fn daemon_toml_path_for(daemon_dir: Option<OsString>, home: Option<OsString>) -> Result<PathBuf> {
    if let Some(dir) = daemon_dir {
        return Ok(PathBuf::from(dir).join("daemon.toml"));
    }
    let home = home.context("could not resolve a home directory for the daemon identity store")?;
    Ok(PathBuf::from(home).join(".ralphy").join("daemon.toml"))
}

/// Load the current daemon identity from its production path.
pub fn load_current() -> Result<Option<Identity>> {
    load_from(&daemon_toml_path()?)
}

#[cfg(test)]
mod tests;
