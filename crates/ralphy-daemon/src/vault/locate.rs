//! The checkout a vault verb names: `{repo, checkout?}` read against this daemon's registry.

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
