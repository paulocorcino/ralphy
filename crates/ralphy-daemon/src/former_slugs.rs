//! The one conversion of a desk saved before the repo id was fixed (ADR-0099
//! D4). An older release re-keyed a registry entry and kept the old keys in
//! `former_slugs`; the desk could still name a project by an old key. On
//! start the daemon rewrites `desk.toml` through those keys once, then saves
//! `repos.toml` without them. Nothing else reads `former_slugs`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};

use crate::desk::{self, DeskStore};
use crate::registry;

/// Convert `desk.toml` through the `former_slugs` of `repos.toml`, then drop
/// them. The desk is saved first, so a failure leaves the keys for the next
/// start. Returns whether `repos.toml` held any former key.
pub(crate) fn convert_at_start(registry_path: &Path, desk_path: &Path) -> Result<bool> {
    let mut store = registry::load_from(registry_path)?;
    let aliases = store.take_former_slugs();
    if aliases.is_empty() {
        return Ok(false);
    }
    if desk_path.exists() {
        let old = desk::load_from(desk_path)?;
        let new = desk_through(old.clone(), &aliases);
        if new != old {
            desk::save_to(&new, desk_path).context("saving the converted desk")?;
        }
    }
    registry::save_to(&store, registry_path).context("saving repos.toml without former keys")?;
    Ok(true)
}

/// Every window's, note's and checkout's repo key through `aliases` (former
/// key → current key). A checkout already under the current key wins over one
/// under a former key. Fences are bound to no project (ADR-0051 §6).
fn desk_through(mut store: DeskStore, aliases: &BTreeMap<String, String>) -> DeskStore {
    let current = |repo: &mut String| {
        if let Some(to) = aliases.get(repo.as_str()) {
            to.clone_into(repo);
        }
    };
    store.windows.iter_mut().for_each(|w| current(&mut w.repo));
    store.notes.iter_mut().for_each(|n| current(&mut n.repo));
    let (former, kept): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut store.checkouts)
        .into_iter()
        .partition(|(repo, _)| aliases.contains_key(repo));
    store.checkouts = kept;
    for (repo, name) in former {
        if let Some(to) = aliases.get(&repo) {
            store.checkouts.entry(to.clone()).or_insert(name);
        }
    }
    store
}

#[cfg(test)]
mod tests;
