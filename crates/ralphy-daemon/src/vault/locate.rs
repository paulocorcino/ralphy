//! The checkout a vault verb names: `{repo, checkout?}` read against this daemon's registry, or
//! for the CLI the checkout that holds its folder (ADR-0092 D12).

use std::path::{Component, Path, PathBuf};

use crate::{checkout, registry};

/// Why the checkout of a vault verb could not be found. The texts are the ones the other repo
/// verbs reply.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LocateError {
    #[error("repo registry unreadable")]
    Registry,
    #[error("unknown repo")]
    UnknownRepo,
    #[error(transparent)]
    UnknownCheckout(#[from] checkout::CheckoutError),
    #[error("the folder is in no registered project")]
    OutsideProjects,
}

/// The root folder of the checkout: the registered folder of `slug`, or the agent worktree
/// the payload's `checkout` names, confined under it.
pub(crate) fn checkout_root(
    registry_path: &Path,
    slug: &str,
    payload: &serde_json::Value,
) -> Result<PathBuf, LocateError> {
    let store = registry::load_from(registry_path).map_err(|e| {
        tracing::warn!(
            error = format!("{e:#}"),
            "failed to load the registry for a vault"
        );
        LocateError::Registry
    })?;
    let primary = PathBuf::from(&store.entry(slug).ok_or(LocateError::UnknownRepo)?.path);
    let Some(named) = checkout::from_payload(payload, &primary)? else {
        return Ok(primary);
    };
    let confined = named.confine(&primary).map_err(|e| {
        tracing::debug!(error = %e, "the checkout of a vault verb is not under its repo");
        checkout::CheckoutError::Unknown
    })?;
    Ok(confined.root().to_path_buf())
}

/// The root folder of the checkout that holds the absolute folder `cwd`: the agent worktree it
/// is in, else the registered folder that holds it. A folder in two registered folders belongs
/// to the deeper one.
pub(crate) fn checkout_holding(registry_path: &Path, cwd: &Path) -> Result<PathBuf, LocateError> {
    if !cwd.is_absolute() {
        return Err(LocateError::OutsideProjects);
    }
    let cwd = std::fs::canonicalize(cwd).map_err(|_not_a_folder| LocateError::OutsideProjects)?;
    let store = registry::load_from(registry_path).map_err(|e| {
        tracing::warn!(
            error = format!("{e:#}"),
            "failed to load the registry for a vault"
        );
        LocateError::Registry
    })?;
    let holders = store.repos.values().filter_map(|entry| {
        let primary = PathBuf::from(&entry.path);
        let canonical = std::fs::canonicalize(&primary).ok()?;
        cwd.starts_with(&canonical).then_some((primary, canonical))
    });
    let (primary, canonical) = holders
        .max_by_key(|(_, canonical)| canonical.components().count())
        .ok_or(LocateError::OutsideProjects)?;
    let Some(name) = worktree_name(&canonical, &cwd) else {
        return Ok(canonical);
    };
    let named = checkout::resolve(&name, |n| checkout::is_linked(&primary, n))?;
    let confined = named.confine(&primary).map_err(|e| {
        tracing::debug!(error = %e, "the worktree of a CLI folder is not under its repo");
        checkout::CheckoutError::Unknown
    })?;
    Ok(confined.root().to_path_buf())
}

/// The name of the agent worktree of `primary` that holds `cwd`, both canonical.
fn worktree_name(primary: &Path, cwd: &Path) -> Option<String> {
    let worktrees: PathBuf = checkout::WORKTREES_REL.split('/').collect();
    let rel = cwd.strip_prefix(primary.join(worktrees)).ok()?;
    match rel.components().next()? {
        Component::Normal(name) => name.to_str().map(str::to_owned),
        Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => {
            None
        }
    }
}
