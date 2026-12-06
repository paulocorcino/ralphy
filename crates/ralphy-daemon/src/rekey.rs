//! The registry's self-heal on a gained remote (ADR-0036 amendment 2026-09-16).
//!
//! A repo registered before it had an `origin` is keyed `path-<hash>`; the
//! daemon can SEE that the remote has since appeared — `/api/repos` reads it
//! live — but may not interpret it (ADR-0036 §3: the slug a URL yields is
//! `ralphy-core`'s call). So the daemon does what it does for `project.remove`:
//! it observes the fact and hands the interpretation to `ralphy daemon add`,
//! whose registrar migrates the key. One trigger, on the read that noticed it,
//! synchronous — so the first page that sees the remote already sees
//! `owner/repo`, never a hash it has to reload away.
//!
//! The rename fact itself lives in the registry (`RepoEntry::former_slugs`),
//! not here: a tab that read the desk under the old key and uploads it back —
//! after a migration the daemon never saw, or across a daemon restart — is
//! normalized through that map by the desk routes ([`rekey_desk`]).

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::desk::DeskStore;
use crate::dispatch;
use crate::registry::is_hash_key;

/// The `(slug, remote)` pairs already handed to `ralphy daemon add` this router
/// lifetime, with what came of it. A remote whose URL yields no forge slug
/// leaves the key a hash, and without the memo every page load would respawn
/// the registrar for it; a failed registrar is tried again after a wait.
pub(crate) type HealMemo = Arc<Mutex<HashMap<(String, String), Attempt>>>;

/// What the memo knows of one pair: how many registrars failed in a row, and
/// when the next one may run (`None`: in flight or done, never again).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attempt {
    failures: u32,
    next_at: Option<Instant>,
}

/// How long a pair waits after its first, second, and later failed heal.
const WAITS: [Duration; 3] = [
    Duration::from_mins(1),
    Duration::from_mins(5),
    Duration::from_mins(30),
];

pub(crate) fn heal_memo() -> HealMemo {
    Arc::new(Mutex::new(HashMap::new()))
}

fn lock(memo: &HealMemo) -> MutexGuard<'_, HashMap<(String, String), Attempt>> {
    memo.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One registry row the daemon has observed to be remoteless-keyed with a
/// remote present: what `daemon add` is asked to reconcile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) slug: String,
    pub(crate) path: String,
    pub(crate) remote: String,
}

/// The rows worth a registrar spawn — hash-keyed, with an origin, never
/// claimed or due again after a failure — marked in flight in `memo`, so two
/// reads at once spawn one registrar.
pub(crate) fn claim_candidates<'a>(
    memo: &HealMemo,
    rows: impl Iterator<Item = (&'a str, &'a str, &'a str, Option<&'a str>)>,
    now: Instant,
) -> Vec<Candidate> {
    let mut claimed = lock(memo);
    rows.filter_map(|(slug, project, path, remote)| {
        let remote = remote?;
        if !is_hash_key(project) {
            return None;
        }
        claim(&mut claimed, (slug.to_owned(), remote.to_owned()), now).then(|| Candidate {
            slug: slug.to_owned(),
            path: path.to_owned(),
            remote: remote.to_owned(),
        })
    })
    .collect()
}

fn claim(
    memo: &mut HashMap<(String, String), Attempt>,
    key: (String, String),
    now: Instant,
) -> bool {
    let attempt = memo.entry(key).or_insert(Attempt {
        failures: 0,
        next_at: Some(now),
    });
    let due = attempt.next_at.is_some_and(|at| at <= now);
    if due {
        attempt.next_at = None;
    }
    due
}

/// Record a failed heal of `c` and return how many failed in a row.
fn record_failure(memo: &HealMemo, c: &Candidate, now: Instant) -> u32 {
    let mut memo = lock(memo);
    let attempt = memo
        .entry((c.slug.clone(), c.remote.clone()))
        .or_insert(Attempt {
            failures: 0,
            next_at: None,
        });
    attempt.failures += 1;
    let tried = usize::try_from(attempt.failures.saturating_sub(1)).unwrap_or(usize::MAX);
    let wait = WAITS.get(tried).or(WAITS.last());
    let wait = wait.copied().unwrap_or(Duration::from_mins(30));
    attempt.next_at = Some(now + wait);
    attempt.failures
}

/// Spawn-and-collect `daemon add <path>` per candidate: the CLI re-derives the
/// slug from the remote and migrates the entry (registry, ledger, events sink).
/// Never `--init` — every candidate is a repository already, and a heal must
/// not create one. The child's output is logged, not parsed; the caller
/// re-reads the registry for the truth. A failure is recorded in `memo`, so
/// the pair is tried again after its wait. Returns whether any registrar ran.
/// Blocking (a `wait` per candidate) — run in `spawn_blocking`.
pub(crate) fn heal(
    spawner: &dyn dispatch::Spawner,
    program: &OsStr,
    todo: &[Candidate],
    memo: &HealMemo,
    now: Instant,
) -> bool {
    for c in todo {
        let argv = ["daemon", "add", c.path.as_str()];
        let failure = match dispatch::collect(spawner, program, &argv, Path::new(&c.path), None) {
            Ok((Some(0), out)) => {
                tracing::info!(
                    slug = %c.slug,
                    remote = %c.remote,
                    output = %String::from_utf8_lossy(&out).trim(),
                    "registry re-keyed after a gained remote"
                );
                continue;
            }
            Ok((code, out)) => format!(
                "the registrar exited with {code:?}: {}",
                String::from_utf8_lossy(&out).trim()
            ),
            Err(e) => format!("could not spawn the registrar: {e:#}"),
        };
        log_failure(c, &failure, record_failure(memo, c, now));
    }
    !todo.is_empty()
}

/// Warn on the first failure of a pair only; a pair that keeps failing would
/// otherwise fill the log every wait.
fn log_failure(c: &Candidate, failure: &str, failures: u32) {
    if failures == 1 {
        tracing::warn!(slug = %c.slug, remote = %c.remote, %failure,
            "the registry entry was not re-keyed; the hash key stays and it is tried again later");
    } else {
        tracing::debug!(slug = %c.slug, remote = %c.remote, %failure, failures,
            "the registry entry was not re-keyed again");
    }
}

/// Rewrite every desk record's `repo` and every `checkouts` key through
/// `aliases` (former slug → the key it now lives under). Pure. When a stale
/// checkout selection collides with one already under the canonical key, the
/// canonical one wins — it is the newer fact. A note card's `repo` is rewritten
/// too (ADR-0064 §2 as amended: a card names the project its file lives in).
/// Fences pass through — a fence is never bound to a project (ADR-0051 §6).
pub(crate) fn rekey_desk(mut store: DeskStore, aliases: &BTreeMap<String, String>) -> DeskStore {
    if aliases.is_empty() {
        return store;
    }
    for record in &mut store.windows {
        rekey_repo(&mut record.repo, aliases);
    }
    for note in &mut store.notes {
        rekey_repo(&mut note.repo, aliases);
    }
    store.checkouts = rekey_checkouts(&store.checkouts, aliases);
    store
}

/// The current project key according to the registry-derived aliases.
pub(crate) fn canonical_key<'a>(repo: &'a str, aliases: &'a BTreeMap<String, String>) -> &'a str {
    aliases.get(repo).map_or(repo, String::as_str)
}

fn rekey_repo(repo: &mut String, aliases: &BTreeMap<String, String>) {
    *repo = canonical_key(repo, aliases).to_owned();
}

/// The checkout selections under their canonical keys.
fn rekey_checkouts(
    old: &BTreeMap<String, String>,
    aliases: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut checkouts = BTreeMap::new();
    // Canonical keys first, so a stale alias never overwrites one.
    for (repo, name) in old {
        if !aliases.contains_key(repo) {
            checkouts.insert(repo.clone(), name.clone());
        }
    }
    for (repo, name) in old {
        if let Some(to) = aliases.get(repo) {
            checkouts.entry(to.clone()).or_insert_with(|| name.clone());
        }
    }
    checkouts
}

#[cfg(test)]
mod tests;
