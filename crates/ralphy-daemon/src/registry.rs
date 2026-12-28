//! The daemon's repo registry (docs/adr/0032): the set of repos Ralphy knows
//! about, keyed by `owner/repo` slug, persisted in the global store
//! (`<home>/.ralphy/repos.toml`) — never under a repo-local `.ralphy/`.
//!
//! Pure sync and path-explicit, mirroring `identity`: tests pass a temp path and
//! never mutate the process-global env (the `RALPHY_*_DIR` env-race trap). The
//! CLI (which has `ralphy-core`) computes the slug and calls this store; this
//! module never depends on `ralphy-core` (ADR-0032: the daemon must not import
//! the core); it reads git facts through `ralphy-git-read` (ADR-0069). Reachability is
//! computed at read time, never persisted — a stale
//! flag would contradict "never removed automatically" and self-healing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ralphy_git_read::Head;
use serde::{Deserialize, Serialize};

/// One registered repo: its filesystem path. Reachability is derived, not
/// stored, so a moved repo self-heals and a returned repo un-greys with no write.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoEntry {
    pub path: String,
    /// RETIRED (ADR-0099 D4): the keys an older release re-keyed this entry
    /// from. Kept as loaded until the daemon's start conversion of the desk
    /// takes them ([`RegistryStore::take_former_slugs`]); no code adds one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    former_slugs: Vec<String>,
    /// The project identity, `owner/repo`, when it differs from the key
    /// (ADR-0099). Absent means the key is the identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// RETIRED (ADR-0063 §3, #408): the experimental `claude --worktree` opt-in.
    /// Loaded so an older `repos.toml` still parses, never read for behaviour,
    /// never written back — a console opens in the worktree the picker selected.
    #[serde(default, skip_serializing)]
    console_worktree: Option<bool>,
}

impl RepoEntry {
    /// The project identity: the `project` attribute, else the entry's key.
    pub fn project_identity<'a>(&'a self, key: &'a str) -> &'a str {
        self.project.as_deref().unwrap_or(key)
    }

    /// What the operator calls this entry, stored under `key`: see [`project_name`].
    pub fn project_name(&self, key: &str) -> String {
        project_name(self.project_identity(key), &self.path)
    }

    /// Whether the stored path currently resolves to a directory. Computed on
    /// each read — an unreachable repo is flagged, never removed.
    pub fn reachable(&self) -> bool {
        Path::new(&self.path).is_dir()
    }

    /// The absolute, canonical native path of the repo root — what the explorer
    /// joins a relative path onto for "Copy full path". Separate from
    /// [`Self::path`], which stays byte-identical to what git's `--show-toplevel`
    /// stored (forward-slashed on Windows) because peers parse it.
    ///
    /// The verbatim prefix `canonicalize` returns on Windows is stripped: it is a
    /// Win32 API escape hatch, not something an operator pastes into a shell. The
    /// UNC form is stripped FIRST and restored to its `\\server\share` spelling —
    /// stripping only `\\?\` would leave the literal `UNC\server\share`, which is
    /// not a path in any shell. `None` when the repo is unreachable.
    pub fn root(&self) -> Option<String> {
        let canon = std::fs::canonicalize(&self.path).ok()?;
        let s = canon.to_string_lossy().into_owned();
        Some(match s.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned(),
        })
    }

    /// What HEAD points at, read through `ralphy-git-read` (ADR-0069 D4).
    /// `None` when the path is not a repo or git cannot answer. Spawns git, so
    /// callers on the async reactor MUST run this in `spawn_blocking`.
    pub fn head(&self) -> Option<Head> {
        match ralphy_git_read::head(Path::new(&self.path)) {
            Ok(head) => Some(head),
            Err(e) => {
                tracing::debug!(path = %self.path, error = %e, "no head for repo");
                None
            }
        }
    }

    /// The current branch name. `None` for a detached HEAD or when
    /// [`Self::head`] has no answer. Spawns git, like [`Self::head`].
    pub fn head_branch(&self) -> Option<String> {
        match self.head()? {
            Head::Branch { name } => Some(name),
            Head::Detached { .. } => None,
        }
    }

    /// Whether the working tree has uncommitted changes, by the change-set
    /// rule (`.ralphy/` never counts). `false` when git cannot answer (no
    /// working-tree state to report). Spawns git — run in `spawn_blocking`.
    pub fn dirty(&self) -> bool {
        match ralphy_git_read::dirty(Path::new(&self.path)) {
            Ok(dirty) => dirty,
            Err(e) => {
                tracing::debug!(path = %self.path, error = %e, "no dirty bit for repo");
                false
            }
        }
    }

    /// Whether `root` names this entry's directory. Canonical paths decide when
    /// both resolve; otherwise the two strings are compared normalized — `\`
    /// and `/` alike, no trailing separator, ASCII case-folded on Windows —
    /// so an unreachable entry still matches the spelling that registered it.
    pub fn same_root(&self, root: &Path) -> bool {
        if let (Ok(a), Ok(b)) = (
            std::fs::canonicalize(&self.path),
            std::fs::canonicalize(root),
        ) {
            return a == b;
        }
        normalize_path(&self.path) == normalize_path(&root.to_string_lossy())
    }

    /// The `origin` remote URL. `None` when there is no `origin`, the URL is
    /// empty, or git cannot answer. Spawns git — run in `spawn_blocking`.
    pub fn remote(&self) -> Option<String> {
        ralphy_git_read::origin_url(Path::new(&self.path))
    }
}

/// Whether `slug` is the remoteless fallback key `path-<hash>`. The `/` test
/// is not optional: a forge repo literally named `owner/path-utils` is NOT
/// this case (#332).
pub fn is_hash_key(slug: &str) -> bool {
    !slug.contains('/') && slug.starts_with("path-")
}

/// What the operator calls a project: its identity (`owner/repo`), or, for the
/// remoteless `path-<hash>` identity, the last folder of its path. The hash
/// means nothing to a person. With no folder to name, the identity stands.
pub fn project_name(project: &str, path: &str) -> String {
    if is_hash_key(project) {
        // Windows and POSIX spellings in one pass; a trailing separator is
        // stripped first, or `C:\src\widget\` names the empty string.
        let folder = path
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        if !folder.is_empty() && !folder.ends_with(':') {
            return folder.to_owned();
        }
    }
    project.to_owned()
}

/// The string form [`RepoEntry::same_root`] falls back to: one separator, no
/// trailing one, case-folded where the filesystem is (Windows).
fn normalize_path(s: &str) -> String {
    let unified = s.replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_owned()
    }
}

/// The persisted registry: slug → entry. The slug carries a `/`, so TOML quotes
/// the key (see the round-trip test).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryStore {
    #[serde(default)]
    pub repos: BTreeMap<String, RepoEntry>,
}

impl RegistryStore {
    /// Insert or overwrite the entry for `slug`. Overwriting is the self-heal:
    /// a moved repo re-registers under the same slug with its new path. The
    /// entry's `project` survives the overwrite, and so do the retired
    /// `former_slugs` until the daemon's start conversion takes them.
    pub fn upsert(&mut self, slug: &str, path: &str) {
        let (former_slugs, project) = self
            .repos
            .get(slug)
            .map_or_default(|e| (e.former_slugs.clone(), e.project.clone()));
        self.repos.insert(
            slug.into(),
            RepoEntry {
                path: path.into(),
                former_slugs,
                project,
                console_worktree: None,
            },
        );
    }

    /// Every slug whose entry names `root` (see [`RepoEntry::same_root`]), in
    /// key order. Plural because the pre-migration registrar could leave the
    /// same path under both its `path-<hash>` and its `owner/repo` key.
    pub fn slugs_for_path(&self, root: &Path) -> Vec<String> {
        self.repos
            .iter()
            .filter(|(_, e)| e.same_root(root))
            .map(|(slug, _)| slug.clone())
            .collect()
    }

    /// The slug and the canonical root of the project that holds the canonical path
    /// `file`; the nearest one, when a project is inside another.
    pub fn holder_of(&self, file: &Path) -> Option<(&str, PathBuf)> {
        let roots = self.repos.iter().filter_map(|(slug, entry)| {
            let root = std::fs::canonicalize(&entry.path).ok()?;
            Some((slug.as_str(), root))
        });
        roots
            .filter(|(_, root)| file.starts_with(root))
            .max_by_key(|(_, root)| root.components().count())
    }

    /// Remove every entry's retired `former_slugs` and return them as a map
    /// of former key → current key. A former key that is a current key too
    /// is left out: the current entry wins.
    pub fn take_former_slugs(&mut self) -> BTreeMap<String, String> {
        let mut aliases = BTreeMap::new();
        for (slug, entry) in &mut self.repos {
            for former in std::mem::take(&mut entry.former_slugs) {
                aliases.insert(former, slug.clone());
            }
        }
        aliases.retain(|former, _| !self.repos.contains_key(former));
        aliases
    }

    /// The slugs whose entry still carries the retired `console_worktree` key
    /// (presence, not value) — what the startup notice names once.
    pub fn retired_console_worktree(&self) -> Vec<&str> {
        self.repos
            .iter()
            .filter(|(_, e)| e.console_worktree.is_some())
            .map(|(slug, _)| slug.as_str())
            .collect()
    }

    /// Remove the entry for `slug`; `true` when one was present (idempotent:
    /// removing an absent slug returns `false`).
    pub fn remove(&mut self, slug: &str) -> bool {
        self.repos.remove(slug).is_some()
    }

    /// The entry for `slug`, if registered.
    pub fn entry(&self, slug: &str) -> Option<&RepoEntry> {
        self.repos.get(slug)
    }

    /// `read` of every entry, in key order, on up to [`READ_THREADS`] threads.
    /// An entry's git reads spawn processes, so the list costs its slowest
    /// part, not the sum of its entries.
    pub fn read_entries<T: Send>(&self, read: impl Fn(&str, &RepoEntry) -> T + Sync) -> Vec<T> {
        let entries: Vec<(&String, &RepoEntry)> = self.repos.iter().collect();
        let part = entries.len().div_ceil(READ_THREADS).max(1);
        let read = &read;
        std::thread::scope(|scope| {
            let parts: Vec<_> = entries
                .chunks(part)
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|(slug, e)| read(slug, e))
                            .collect::<Vec<T>>()
                    })
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|handle| match handle.join() {
                    Ok(rows) => rows,
                    Err(panic) => std::panic::resume_unwind(panic),
                })
                .collect()
        })
    }
}

/// The threads [`RegistryStore::read_entries`] reads on. Measured on Windows
/// 11 (2026-12-10, 11 repos, 33 git reads): 3.4 s on 1 thread, 0.7 s on 8,
/// no faster on 16, because starting a process is the cost.
pub const READ_THREADS: usize = 8;

/// Load a [`RegistryStore`] from `path`, or `Ok(default())` when the file does
/// not exist yet (no repos registered).
pub fn load_from(path: &Path) -> Result<RegistryStore> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).with_context(|| format!("parsing {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(RegistryStore::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Write the store to `path` owner-only, creating the parent directory.
pub fn save_to(store: &RegistryStore, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        crate::owner_only::create_owner_only_dir(parent)?;
    }
    let text = toml::to_string_pretty(store).context("serializing repo registry")?;
    crate::owner_only::write_owner_only(path, text.as_bytes())
}

/// The production path of `repos.toml`: `$RALPHY_DAEMON_DIR` when set (tests
/// point it at a temp dir), else `<home>/.ralphy/repos.toml` — the same global
/// store root as `daemon.toml`, never a repo-local `.ralphy/`.
pub fn repos_toml_path() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("RALPHY_DAEMON_DIR") {
        return Ok(PathBuf::from(dir).join("repos.toml"));
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .context("could not resolve a home directory for the repo registry store")?;
    Ok(PathBuf::from(home).join(".ralphy").join("repos.toml"))
}

/// Load the current registry from its production path.
pub fn load_current() -> Result<RegistryStore> {
    load_from(&repos_toml_path()?)
}

#[cfg(test)]
mod tests;
