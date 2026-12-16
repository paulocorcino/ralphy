//! The checkout a vault verb names: `{repo, checkout?}` read against this daemon's registry, or
//! for the CLI the checkout that holds its folder or the folder of `--in` (ADR-0092 D12). An
//! agent worktree has no vault of its own: its verbs reach the vault of its registered
//! checkout (D2a).

use std::path::{Path, PathBuf};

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

/// The root folder of the vault of `slug`: its registered folder, also when the payload's
/// `checkout` names one of its agent worktrees, which must be confined under it.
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
    named.confine(&primary).map_err(|e| {
        tracing::debug!(error = %e, "the checkout of a vault verb is not under its repo");
        checkout::CheckoutError::Unknown
    })?;
    Ok(primary)
}

/// The root folder of the registered checkout that holds the absolute folder `cwd`, also when
/// `cwd` is in one of its agent worktrees. A folder in two registered folders belongs to the
/// deeper one.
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
        let canonical = std::fs::canonicalize(&entry.path).ok()?;
        cwd.starts_with(&canonical).then_some(canonical)
    });
    holders
        .max_by_key(|canonical| canonical.components().count())
        .ok_or(LocateError::OutsideProjects)
}

/// Whether the absolute folder `cwd` is in an agent worktree of the registered checkout that
/// holds it. A folder in no registered project is in none.
pub(crate) fn in_agent_worktree(registry_path: &Path, cwd: &Path) -> bool {
    let Ok(checkout) = checkout_holding(registry_path, cwd) else {
        return false;
    };
    let Ok(cwd) = std::fs::canonicalize(cwd) else {
        return false;
    };
    let worktrees = checkout.join(checkout::WORKTREES_REL);
    cwd.strip_prefix(worktrees)
        .is_ok_and(|inside| inside.components().next().is_some())
}
