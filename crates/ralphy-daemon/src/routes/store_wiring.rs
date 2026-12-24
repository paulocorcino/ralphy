//! The stores beside `repos.toml` that the router opens once: the identity,
//! the audit log, the watches, and the start conversions.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{watch_stores, Push};
use crate::{audit, fleet, identity, registry, session};

/// The audit log (ADR-0074) in the store beside `repos.toml`; a store with no
/// directory (a test's bare relative name) keeps no log. It pushes
/// `logins.dirty` when the login notices change (#717).
pub(super) fn store_audit(
    registry_path: &Path,
    pushes: &tokio::sync::broadcast::Sender<Push>,
) -> Arc<audit::Audit> {
    let dir = registry_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(Path::to_path_buf);
    Arc::new(audit::Audit::in_dir(dir).with_pushes(pushes.clone()))
}

/// `identity` as a live value whose rename writes the `daemon.toml` beside
/// `repos.toml`, the store the daemon reads its identity from.
pub(crate) fn store_identity(
    identity: Option<identity::Identity>,
    registry_path: &Path,
) -> identity::LiveIdentity {
    identity::LiveIdentity::new(identity, registry_path.with_file_name("daemon.toml"))
}

/// Starts the watch of the registry and peer stores, and the slow refresh of
/// the expensive repos, when a runtime is running.
/// `stores` is the registry file, then the peers directory.
pub(super) fn spawn_watch_stores(
    stores: &[&Path; 2],
    pushes: &tokio::sync::broadcast::Sender<Push>,
    repo_facts: &Arc<crate::repo_facts::RepoFactsFlight>,
    shutdown: &tokio::sync::watch::Receiver<bool>,
) {
    let [registry_path, peers_dir] = stores;
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(watch_stores(
            registry_path.to_path_buf(),
            peers_dir.to_path_buf(),
            pushes.clone(),
            Arc::clone(repo_facts),
            shutdown.clone(),
        ));
        runtime.spawn(crate::repo_facts::refresh_expensive_repos(
            Arc::downgrade(repo_facts),
            registry_path.to_path_buf(),
            pushes.clone(),
            shutdown.clone(),
        ));
    }
}

/// The desk's path, after the start's passes over it: the former slugs, and
/// the inactive consoles of its windows. It also notices the retired
/// `console_worktree` key (ADR-0063 §3, #408) HERE and nowhere else:
/// production builds the router once, which makes this "logged once" without
/// a `Once`; `load_from` and the routes never log it.
pub(super) fn open_desk(registry_path: &Path, sessions: &session::SessionManager) -> PathBuf {
    warn_retired_console_worktree(registry_path);
    // The desk (ADR-0050) is a sibling of `repos.toml`, so it inherits the
    // `$RALPHY_DAEMON_DIR` rooting `registry_path` already resolved: derived
    // here, never a `router` parameter, so the public signature holds.
    let desk_path = registry_path.with_file_name("desk.toml");
    convert_former_slugs(registry_path, &desk_path);
    sessions.keep_consoles_of(&desk_path);
    desk_path
}

fn warn_retired_console_worktree(registry_path: &Path) {
    match registry::load_from(registry_path) {
        Ok(store) => {
            for slug in store.retired_console_worktree() {
                tracing::warn!(
                    %slug,
                    "repos.toml: the `console_worktree` setting is no longer used and is \
                    removed the next time the file is saved; a console now opens in the \
                    worktree you pick"
                );
            }
        }
        Err(e) => tracing::warn!(error = %e, "repo registry unreadable at startup"),
    }
}

/// The one start conversion of a desk saved under former repo keys. Built
/// once per router, like the notice above.
fn convert_former_slugs(registry_path: &Path, desk_path: &Path) {
    match crate::former_slugs::convert_at_start(registry_path, desk_path) {
        Ok(true) => tracing::info!("the desk now names each project by its current key"),
        Ok(false) => {}
        Err(e) => tracing::warn!(error = %format!("{e:#}"), "the desk was not converted"),
    }
}

/// Expire the idle peer watch subscriptions, while any router still holds
/// them. Outside a runtime (a router built in a sync test) nothing runs.
pub(crate) fn spawn_watch_sub_sweep(peer_watch_subs: &Arc<fleet::watchsub::WatchSubs>) {
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        let weak_subs = Arc::downgrade(peer_watch_subs);
        runtime.spawn(async move {
            let mut interval = tokio::time::interval(fleet::watchsub::IDLE_EXPIRY / 2);
            interval.tick().await;
            loop {
                interval.tick().await;
                let Some(subs) = weak_subs.upgrade() else {
                    break;
                };
                subs.sweep(fleet::watchsub::IDLE_EXPIRY);
            }
        });
    }
}
