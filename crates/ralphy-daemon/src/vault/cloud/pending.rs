//! A change that waits for a main daemon (ADR-0103, amendment 2026-12-14). A daemon with no
//! connection of its own keeps, per vault, the time of the first change no send has carried
//! (`pending_since` in `cloud-vaults.json`), until a recorded send carries the bytes of the
//! vault file. A change that waits [`PENDING_ALERT_AFTER`] raises a request.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;

use super::super::format;
use super::super::FILE_NAME;
use super::for_main::vault_checkouts;
use super::state::{hash_of, read_states, update, VaultSpace};
use super::{file_vault_id, Problem, SendProblem};

/// How long a change waits before it raises a request: a night with the main daemon off is
/// no request.
pub(crate) const PENDING_ALERT_AFTER: Duration = Duration::from_hours(24);

/// The vault of `checkout` changed and no send ran at `now`: keep the change as waiting, while
/// the vault space is on, the vault is not excluded, and its bytes are not the last ones
/// sent. An earlier wait is kept. A vault with no vault id yet is not kept.
pub(super) fn keep(checkout: &Path, store: &Path, now: jiff::Timestamp) -> anyhow::Result<()> {
    let path = checkout.join(FILE_NAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let Some(id) = format::vault_id(&bytes).ok().flatten() else {
        return Ok(());
    };
    let (id, hash) = (id.to_string(), hash_of(&bytes));
    let states = read_states(store);
    if !states.vault_space || states.excluded.contains(&id) {
        return Ok(());
    }
    update(store, |states| {
        let before = states.vaults.get(&id);
        if before.and_then(|s| s.sent_hash.as_deref()) == Some(hash.as_str()) {
            return;
        }
        let since = before
            .and_then(|s| s.pending_since.clone())
            .unwrap_or_else(|| now.to_string());
        let space = VaultSpace {
            pending_since: Some(since),
            ..VaultSpace::pending(before)
        };
        states.vaults.insert(id, space);
    })
}

/// The vaults of the registry at `registry_path` whose change has waited at least
/// [`PENDING_ALERT_AFTER`] at `now`, while the vault space of the store `store` is on.
pub(super) fn waiting_too_long(
    store: &Path,
    registry_path: &Path,
    now: jiff::Timestamp,
) -> Vec<SendProblem> {
    let states = read_states(store);
    if !states.vault_space {
        return Vec::new();
    }
    let excluded = states.excluded;
    let waiting: BTreeMap<String, String> = states
        .vaults
        .into_iter()
        .filter(|(id, _)| !excluded.contains(id))
        .filter_map(|(id, space)| Some((id, space.pending_since?)))
        .filter(|(_, since)| waited_too_long(since, now))
        .collect();
    if waiting.is_empty() {
        return Vec::new();
    }
    let checkouts = match vault_checkouts(registry_path) {
        Ok(checkouts) => checkouts,
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the waiting vaults could not be found"
            );
            return Vec::new();
        }
    };
    checkouts
        .into_iter()
        .filter_map(|found| {
            let id = file_vault_id(&found.root)?.to_string();
            let since = waiting.get(&id)?.clone();
            Some(SendProblem {
                vault_id: id,
                checkout: found.root,
                problem: Problem::NoSender,
                error: String::new(),
                since,
            })
        })
        .collect()
}

fn waited_too_long(since: &str, now: jiff::Timestamp) -> bool {
    let Ok(since) = since.parse::<jiff::Timestamp>() else {
        tracing::debug!(since, "a pending change has an unreadable time");
        return false;
    };
    jiff::SignedDuration::try_from(PENDING_ALERT_AFTER)
        .is_ok_and(|alert| now.duration_since(since) >= alert)
}

#[cfg(test)]
mod tests;
