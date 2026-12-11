//! Registering a repo with the daemon — `daemon add` and the passive
//! registration every `run`/`triage`/`init` performs — as ONE path-aware act.
//!
//! The registry key is frozen at the first registration (ADR-0099): `owner/repo`
//! from the `origin` remote, or `path-<hash>` when there is none. The remote is
//! not frozen, so the project identity is an attribute of the entry: a repo
//! that gains or changes its remote keeps its key, and its `project` becomes
//! the new identity. The usage ledger and the events sink are kept per project
//! identity, so they move to the new one.
//!
//! The rule for the identity (ADR-0036 amendment 2026-09-16): **a forge slug
//! always wins; a hash never displaces a forge slug.** A remote that was
//! removed does not regress the identity — that would strand the project's
//! history behind a `git remote remove` typo.

use std::path::Path;

use anyhow::{bail, Result};

use ralphy_core::git;
use ralphy_daemon::registry::{self, RegistryStore};
use ralphy_daemon::watch::{fs_class, FsClass};

use crate::doctor::slow_disk_text;
use crate::events::config::EventsStore;

/// What one registration did: the key the repo lives under, its project
/// identity, the former identities whose side stores move to it, and the hash
/// identity that was NOT taken because a forge identity already names the path.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Registration {
    pub(crate) slug: String,
    pub(crate) project: String,
    pub(crate) migrated_from: Vec<String>,
    pub(crate) declined: Option<String>,
}

/// Whether `slug` is a forge identity (`owner/repo`) rather than the remoteless
/// `path-<hash>` fallback. The `/` is what `slug_from_url` always yields, so a
/// GitHub repo literally named `path-utils` is still a forge identity.
fn is_forge(slug: &str) -> bool {
    slug.contains('/')
}

/// The key of the entry this path keeps, among the entries naming it: the one
/// whose identity is `derived`, else one with a forge identity, else the first.
/// The pre-migration registrar could leave one path under two keys.
fn kept_key(store: &RegistryStore, matches: &[String], derived: &str) -> Option<String> {
    let identity = |key: &String| store.entry(key).map(|e| e.project_identity(key).to_owned());
    matches
        .iter()
        .find(|k| identity(k).as_deref() == Some(derived))
        .or_else(|| {
            matches
                .iter()
                .find(|k| identity(k).is_some_and(|p| is_forge(&p)))
        })
        .or_else(|| matches.first())
        .cloned()
}

/// A registered entry, not at `repo_root`, whose project identity is `project`:
/// its key and path.
fn same_project_elsewhere(
    store: &RegistryStore,
    project: &str,
    repo_root: &Path,
) -> Option<(String, String)> {
    store
        .repos
        .iter()
        .find(|(key, e)| e.project_identity(key) == project && !e.same_root(repo_root))
        .map(|(key, e)| (key.clone(), e.path.clone()))
}

/// The key a path with no entry takes: the entry of the same project whose path
/// is gone (the moved-repo case), else `derived`. A second clone — the same
/// project at a path that still exists — is refused, because one project has
/// one entry (ADR-0036 amendment "the registry verbs" §2).
fn key_for_new_path(store: &RegistryStore, derived: &str, repo_root: &Path) -> Result<String> {
    match same_project_elsewhere(store, derived, repo_root) {
        Some((key, path)) if Path::new(&path).is_dir() => {
            bail!(already_added(derived, &key, &path))
        }
        Some((key, _)) => Ok(key),
        None => untaken_key(store, derived),
    }
}

/// The refusal of a second clone of `project`, whose entry `key` is at `path`.
fn already_added(project: &str, key: &str, path: &str) -> String {
    format!(
        "{project} is already added from {path}; use that clone, or remove it first with {}",
        remove_command(key)
    )
}

/// The command that removes the entry `key` from the registry.
fn remove_command(key: &str) -> String {
    format!("`ralphy daemon remove {key}`")
}

/// `derived` as a new key, refused when it is still the key of another
/// project: after a rename an entry keeps the key `o/r` with the project `o/s`.
fn untaken_key(store: &RegistryStore, derived: &str) -> Result<String> {
    match store.entry(derived) {
        Some(e) => bail!(
            "{derived} is the key of the project {} at {}; clone from the project's current \
             URL, or remove that entry first with {}",
            e.project_identity(derived),
            e.path,
            remove_command(derived)
        ),
        None => Ok(derived.to_owned()),
    }
}

/// Remove every entry of the path other than `key`, adding each one's identity
/// to `migrated_from` when it is not `project`, so its side stores move too.
fn drop_duplicates(
    store: &mut RegistryStore,
    matches: &[String],
    key: &str,
    project: &str,
    migrated_from: &mut Vec<String>,
) {
    for duplicate in matches.iter().filter(|k| *k != key) {
        let identity = store
            .entry(duplicate)
            .map(|e| e.project_identity(duplicate).to_owned());
        store.remove(duplicate);
        if let Some(identity) = identity.filter(|p| p != project && !migrated_from.contains(p)) {
            migrated_from.push(identity);
        }
    }
}

/// Register `repo_root` in the registry at `registry_path`: find its entry by
/// path, keep the key, set the project identity, save. Registry only —
/// path-explicit, no env, no printing; the side stores follow in
/// [`migrate_side_stores`].
pub(crate) fn register_or_migrate(registry_path: &Path, repo_root: &Path) -> Result<Registration> {
    let derived = git::project_slug(repo_root);
    let mut store = registry::load_from(registry_path)?;
    let matches = store.slugs_for_path(repo_root);
    let key = match kept_key(&store, &matches, &derived) {
        Some(key) => key,
        None => key_for_new_path(&store, &derived, repo_root)?,
    };
    let previous = store
        .entry(&key)
        .map(|e| e.project_identity(&key).to_owned());

    // A hash never displaces a forge identity: when the remote is gone (or its
    // URL no longer parses) the forge identity stays and the hash is declined.
    let (project, declined) = match previous.as_deref() {
        Some(prev) if is_forge(prev) && !is_forge(&derived) => (prev.to_owned(), Some(derived)),
        _ => (derived, None),
    };
    if let Some((other, path)) = same_project_elsewhere(&store, &project, repo_root) {
        if Path::new(&path).is_dir() {
            bail!(already_added(&project, &other, &path));
        }
    }

    let mut migrated_from: Vec<String> = previous.into_iter().filter(|p| *p != project).collect();
    drop_duplicates(&mut store, &matches, &key, &project, &mut migrated_from);
    store.upsert(&key, &repo_root.to_string_lossy());
    if let Some(entry) = store.repos.get_mut(&key) {
        entry.project = (project != key).then(|| project.clone());
    }
    registry::save_to(&store, registry_path)?;
    Ok(Registration {
        slug: key,
        project,
        migrated_from,
        declined,
    })
}

/// Carry the usage ledger and the events sink from every former identity of
/// the registration to its project identity. Best effort per store: a failure
/// warns and the others still run.
pub(crate) fn migrate_side_stores(reg: &Registration) {
    if reg.migrated_from.is_empty() {
        return;
    }
    let sources: Vec<&str> = reg.migrated_from.iter().map(String::as_str).collect();
    carry_ledgers(&sources, &reg.project);
    carry_events_sink(&sources, &reg.project);
}

/// Rename the usage ledger of every key in `sources` to `to`. A failure warns
/// and the old file stays.
fn carry_ledgers(sources: &[&str], to: &str) {
    for from in sources {
        match ralphy_core::ledger::rename_project(from, to) {
            Ok(true) => {
                tracing::info!(from, to = %to, "usage ledger carried to the new project key");
            }
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(
                    error = %e, from, to = %to,
                    "usage ledger not carried; the old file stays"
                );
            }
        }
    }
}

/// Move the events sink of the first key in `sources` that has one to `to`. A
/// failure warns.
fn carry_events_sink(sources: &[&str], to: &str) {
    match EventsStore::load() {
        Ok(mut events) => {
            let moved = sources.iter().any(|from| events.rekey(from, to));
            if moved {
                if let Err(e) = events.save() {
                    tracing::warn!(error = %e, "events sink not carried to the new project key");
                }
            }
        }
        Err(e) => tracing::warn!(error = %e, "events store unreadable; sink not carried"),
    }
}

/// The lines `daemon add` prints for `reg`, in order. `class` is the class of
/// the disk that holds `repo`.
fn report_lines(reg: &Registration, repo: &Path, class: FsClass) -> Vec<String> {
    let mut lines: Vec<String> = reg
        .migrated_from
        .iter()
        .map(|old| format!("migrated {old} → {}", reg.project))
        .collect();
    if let Some(hash) = &reg.declined {
        lines.push(format!(
            "kept {} (origin no longer yields a forge slug; {hash} not taken)",
            reg.project
        ));
    }
    lines.push(format!("registered {} → {}", reg.project, repo.display()));
    if class == FsClass::SendsNone {
        lines.push(slow_disk_text(&reg.project));
    }
    lines
}

/// `daemon add` after the path resolved: register `repo` and print what changed.
pub(crate) fn add_and_report(repo: &Path) -> Result<()> {
    let registry_path = registry::repos_toml_path()?;
    let reg = register_or_migrate(&registry_path, repo)?;
    migrate_side_stores(&reg);
    for line in report_lines(&reg, repo, fs_class(repo)) {
        outln!("{line}");
    }
    Ok(())
}

/// Register `repo_root` in the registry at `registry_path` (registry only —
/// the thin form `bootstrap`'s test and the passive path share).
pub(crate) fn register_repo_at(registry_path: &Path, repo_root: &Path) -> Result<Registration> {
    register_or_migrate(registry_path, repo_root)
}

/// Best-effort passive registration for the run/triage/init entry paths. AC5:
/// this MUST NEVER fail a run — the `()` return type structurally forbids
/// propagating an error; a failed write only logs a warning and the run
/// proceeds. Absent from the UI until the next successful write is acceptable.
/// Never prints: the run presenter owns stdout.
pub(crate) fn register_repo(repo_root: &Path) {
    let result = registry::repos_toml_path().and_then(|path| register_repo_at(&path, repo_root));
    match result {
        Ok(reg) => migrate_side_stores(&reg),
        Err(e) => {
            tracing::warn!(error = %e, "failed to register repo with the daemon; run proceeds");
        }
    }
}

#[cfg(test)]
mod tests;
