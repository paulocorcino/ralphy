//! A change that waits for a main daemon (ADR-0103, amendment 2026-12-14). A daemon with no
//! connection of its own keeps, per vault, the time of the first change no send has carried
//! (`pending_since` in `cloud-vaults.json`), until a recorded send carries the bytes of the
//! vault file. A change that waits [`PENDING_ALERT_AFTER`] raises a request.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;

use super::super::FILE_NAME;
use super::for_main::vault_checkouts;
use super::schedule::Scheduler;
use super::state::{hash_of, read_states, update, VaultSpace};
use super::{file_vault_id, id_in, Problem, SendProblem};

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
    let Some(id) = id_in(&bytes, path.display()) else {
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

/// A vault of the registry whose change waits for a send.
struct Waiting {
    vault_id: String,
    checkout: PathBuf,
    /// RFC 3339: the first change no send has carried.
    since: String,
}

/// What the vaults whose change waits in the store `store` need at `now`: on a daemon whose
/// `scheduler` sends by itself, each gets a send; else each that has waited at least
/// [`PENDING_ALERT_AFTER`] is a problem.
pub(super) fn not_sent(
    store: &Path,
    registry_path: &Path,
    scheduler: Option<&Arc<Scheduler>>,
    now: jiff::Timestamp,
) -> Vec<SendProblem> {
    let waiting = waiting_checkouts(store, registry_path);
    if waiting.is_empty() {
        return Vec::new();
    }
    if let Some(scheduler) = scheduler.filter(|s| s.sends_by_itself()) {
        for vault in &waiting {
            scheduler.send_waiting(&vault.checkout);
        }
        return Vec::new();
    }
    waiting
        .into_iter()
        .filter(|vault| waited_too_long(&vault.since, now))
        .map(|vault| SendProblem {
            vault_id: vault.vault_id,
            checkout: vault.checkout,
            problem: Problem::NoSender,
            error: String::new(),
            since: vault.since,
        })
        .collect()
}

/// The vaults of the registry at `registry_path` whose change waits for a send, while the
/// vault space of the store `store` is on.
fn waiting_checkouts(store: &Path, registry_path: &Path) -> Vec<Waiting> {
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
            let vault_id = file_vault_id(&found.root)?.to_string();
            let since = waiting.get(&vault_id)?.clone();
            Some(Waiting {
                vault_id,
                checkout: found.root,
                since,
            })
        })
        .collect()
}

/// The vaults of the registry at `registry_path` that have no cloud copy at `now`: the vault
/// space of the store `store` is off, the vault is excluded, or no send of it has succeeded.
pub(super) fn only_here(
    store: &Path,
    registry_path: &Path,
    now: jiff::Timestamp,
) -> Vec<SendProblem> {
    let states = read_states(store);
    let checkouts = match vault_checkouts(registry_path) {
        Ok(checkouts) => checkouts,
        Err(e) => {
            tracing::warn!(
                error = format!("{e:#}"),
                "the vaults with no cloud copy could not be found"
            );
            return Vec::new();
        }
    };
    checkouts
        .into_iter()
        .filter_map(|found| {
            let vault_id = file_vault_id(&found.root)?.to_string();
            let sent = states
                .vaults
                .get(&vault_id)
                .is_some_and(|space| space.last_version.is_some());
            let has_copy = sent && states.vault_space && !states.excluded.contains(&vault_id);
            (!has_copy).then(|| SendProblem {
                vault_id,
                problem: Problem::OnlyHere,
                error: String::new(),
                since: file_time(&found.root).unwrap_or(now).to_string(),
                checkout: found.root,
            })
        })
        .collect()
}

/// When the vault file of `checkout` last changed: how long the vault has had no cloud copy
/// is read from it, since the state file keeps nothing of a vault never sent.
fn file_time(checkout: &Path) -> Option<jiff::Timestamp> {
    let modified = std::fs::metadata(checkout.join(FILE_NAME))
        .ok()?
        .modified()
        .ok()?;
    jiff::Timestamp::try_from(modified).ok()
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
mod only_here_tests;
#[cfg(test)]
mod tests;
