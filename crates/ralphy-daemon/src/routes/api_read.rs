//! The read-only resources: repos, identity, about and agents.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Json;
use axum::Router;
use tokio::sync::broadcast;

use super::AgentLocator;
use super::Push;
use super::RouterShared;
use crate::peer::read_peer_store;
use crate::repo_facts::{self, RepoFactsFlight, RepoRead};
use crate::{dispatch, fleet, identity, peer, registry, rekey, roster};

#[derive(serde::Deserialize)]
pub(crate) struct AgentsQuery {
    pub(crate) repo: Option<String>,
}

#[derive(serde::Serialize)]
struct RepoView {
    // The repo id (ADR-0099 D6): the registry key, which never changes.
    id: String,
    // Additive: what the operator calls the project (`registry::project_name`).
    // The id of a remoteless repo is a hash key, never a name.
    name: String,
    // Additive (ADR-0099): the project identity; the id when the entry has none.
    project: String,
    path: String,
    reachable: bool,
    // `Some` only on a branch; `head` tells a detached HEAD from no answer.
    branch: Option<String>,
    // Additive (#510): `{"kind":"branch","name"}` or `{"kind":"detached","sha"}`,
    // the shape of `sync.status`. Peers ignore unknown fields.
    head: Option<ralphy_git_read::Head>,
    // Additive (#204): the real working-tree state and origin URL.
    dirty: bool,
    remote: Option<String>,
    // Additive (#362): the canonical ABSOLUTE native root, for the explorer's
    // "Copy full path". `path` is left byte-identical — peers parse it
    // (`fleet::store_from_repos_json`).
    root: Option<String>,
    // Additive (#1267): when the served facts were read, RFC 3339 UTC; `None`
    // when the repo has no facts.
    read_at: Option<String>,
    // Additive (#1267): `false` when the read did not end inside the time
    // budget and the row holds the last facts. An older peer omits it.
    current: bool,
    // Additive (#1267): the moving average of the repo's git reads, in ms;
    // `None` before the first read.
    read_ms: Option<u32>,
}

/// `GET /api/repos`: the registered repos as JSON, each with its live
/// reachability. Read FRESH from disk on every request so a separate `ralphy
/// run` process's write shows up on the next page refresh. A load error yields
/// an empty list with `200` (logged) rather than failing the page. `head`,
/// `dirty` and `remote` come from the git read shared by every caller
/// ([`repo_facts`]); a repo git cannot read has no head, is clean and has no remote.
///
/// The one place the registry self-heals (ADR-0036 amendment 2026-09-16): a
/// `path-<hash>` entry whose repo now HAS an origin is handed to `ralphy daemon
/// add` — synchronously, inside this request — and the registry is re-read, so
/// the first page that could see the remote already sees `owner/repo`. Once per
/// `(slug, remote)` for this router's lifetime.
pub(crate) async fn repos_route(
    registry_path: PathBuf,
    memo: rekey::HealMemo,
    facts: Arc<RepoFactsFlight>,
    pushes: broadcast::Sender<Push>,
) -> Response {
    let store = match registry::load_from(&registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::warn!(error = %e, "failed to load repo registry; serving empty list");
            registry::RegistryStore::default()
        }
    };
    let views = repo_views(&facts, store, &pushes).await;
    let views = match heal_remoteless(registry_path, memo, &views).await {
        Some(healed) => repo_views(&facts, healed, &pushes).await,
        None => views,
    };
    Json(views).into_response()
}

/// The rows of `store`. `reachable` and `root` stat the disk, so the rows are
/// built off the reactor once the git facts are read.
async fn repo_views(
    flight: &Arc<RepoFactsFlight>,
    store: registry::RegistryStore,
    pushes: &broadcast::Sender<Push>,
) -> Vec<RepoView> {
    let facts = repo_facts::read_all(flight, &store, pushes).await;
    match tokio::task::spawn_blocking(move || build_views(&store, &facts)).await {
        Ok(views) => views,
        Err(e) => {
            tracing::warn!(error = %e, "the repo rows did not complete; serving none");
            Vec::new()
        }
    }
}

fn build_views(
    store: &registry::RegistryStore,
    reads: &HashMap<String, RepoRead>,
) -> Vec<RepoView> {
    store.read_entries(|slug, entry| {
        let read = reads.get(slug);
        let facts = read.and_then(|r| r.facts.as_deref());
        let head = facts.map(|f| f.head.clone());
        RepoView {
            id: slug.to_owned(),
            name: entry.project_name(slug),
            project: entry.project_identity(slug).to_owned(),
            path: entry.path.clone(),
            reachable: entry.reachable(),
            branch: match &head {
                Some(ralphy_git_read::Head::Branch { name }) => Some(name.clone()),
                _ => None,
            },
            head,
            dirty: facts.is_some_and(|f| f.dirty),
            remote: facts.and_then(|f| f.remote.clone()),
            root: entry.root(),
            read_at: facts.map(|f| f.read_at.clone()),
            current: read.is_none_or(|r| r.current),
            read_ms: read.and_then(|r| r.read_ms),
        }
    })
}

/// Hands every remoteless entry that now has an origin to `ralphy daemon add`,
/// then reads the registry again; `None` when no entry was handed over or the
/// registry cannot be read after it.
async fn heal_remoteless(
    registry_path: PathBuf,
    memo: rekey::HealMemo,
    views: &[RepoView],
) -> Option<registry::RegistryStore> {
    let now = std::time::Instant::now();
    let todo = rekey::claim_candidates(
        &memo,
        views.iter().map(|v| {
            let (slug, project) = (v.id.as_str(), v.project.as_str());
            (slug, project, v.path.as_str(), v.remote.as_deref())
        }),
        now,
    );
    if todo.is_empty() {
        return None;
    }
    let healed = tokio::task::spawn_blocking(move || {
        rekey::heal(
            &dispatch::ProcessSpawner,
            &dispatch::ralphy_exe(),
            &todo,
            &memo,
            now,
        );
        registry::load_from(&registry_path)
    })
    .await;
    match healed {
        Ok(Ok(healed)) => Some(healed),
        Ok(Err(e)) => {
            tracing::warn!(
                error = %e,
                "repo registry unreadable after a re-key; serving the pre-heal list"
            );
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, "the re-key did not complete; serving the pre-heal list");
            None
        }
    }
}

/// `GET /api/identity`: the loaded identity's `name`/`avatar` as JSON, or 404
/// when the daemon has not been baptized yet.
pub(crate) fn identity_route(identity: Option<identity::Identity>) -> Response {
    #[derive(serde::Serialize)]
    struct IdentityView {
        name: String,
        avatar: String,
    }
    match identity {
        Some(id) => Json(IdentityView {
            name: id.name,
            avatar: id.avatar,
        })
        .into_response(),
        None => (StatusCode::NOT_FOUND, "no identity").into_response(),
    }
}

/// `GET /api/about`: the daemon's static product facts for the workbench About
/// panel — the git-published version (embedded at build time, so it tracks the
/// release tag) and the license/creator/source facts pulled straight from the
/// workspace manifest. Read-only, no secrets.
///
/// It carries no description. The one that was here was
/// `CARGO_PKG_DESCRIPTION`, written for whoever opens the manifest — it cites
/// an ADR path and the rule confining tokio to this crate — and an About card
/// is not that reader. The crate keeps its description; the card says nothing
/// rather than saying the wrong thing to the wrong audience.
pub(crate) async fn about_route() -> Response {
    #[derive(serde::Serialize)]
    struct AboutView {
        name: &'static str,
        version: &'static str,
        /// The release target of this binary; absent when no release has one.
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<&'static str>,
        /// It keeps which consoles of another desk are Always on, and starts
        /// them by itself (ADR-0083 D10).
        keeps_always_on: bool,
        license: &'static str,
        repository: &'static str,
        creator: &'static str,
    }
    Json(AboutView {
        name: "ralphy",
        // Embedded by build.rs from `git describe --tags` (falls back to the
        // Cargo manifest version off a tarball).
        version: env!("RALPHY_VERSION"),
        target: ralphy_release::target_for(std::env::consts::OS, std::env::consts::ARCH),
        keeps_always_on: true,
        // From the workspace manifest (`license`/`repository` are inherited).
        license: env!("CARGO_PKG_LICENSE"),
        repository: env!("CARGO_PKG_REPOSITORY"),
        creator: "Paulo Corcino",
    })
    .into_response()
}

/// The roster of this daemon. The first read of the `OpenCode` version starts
/// a program, so it is built off the async worker.
async fn local_roster(locator: AgentLocator) -> Response {
    match tokio::task::spawn_blocking(move || roster::roster_with(locator.as_ref())).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "the roster task did not finish");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `GET /api/agents[?repo=<routed-ref>]`: roster and presence snapshot from the
/// environment that owns `repo`. A peer request deliberately omits `repo`, so
/// the owning daemon computes locally and federation cannot recurse.
pub(crate) async fn agents_route(
    Query(query): Query<AgentsQuery>,
    peers_dir: PathBuf,
    daemon_id: String,
    locator: AgentLocator,
    bound_port: u16,
) -> Response {
    let Some(repo_ref) = query.repo.as_deref() else {
        return local_roster(locator).await;
    };
    let (descriptors, rejects) = read_peer_store(peers_dir).await;
    match fleet::route(repo_ref, &daemon_id, &descriptors) {
        fleet::Route::Local { .. } => local_roster(locator).await,
        fleet::Route::Peer { peer, .. } => {
            let status = peer::client::probe(
                peer,
                peer::client::SelfRef {
                    port: bound_port,
                    daemon_id: &daemon_id,
                },
            )
            .await;
            if status != peer::client::PeerStatus::Reachable {
                return (StatusCode::BAD_GATEWAY, status.diagnosis(&peer.environment))
                    .into_response();
            }
            match peer::client::get(peer, "/api/agents").await {
                Ok((200, body)) => (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "application/json")],
                    body,
                )
                    .into_response(),
                Ok((status, _)) => (
                    StatusCode::BAD_GATEWAY,
                    fleet::peer_unreachable(
                        peer,
                        &format!("the peer answered HTTP {status} to the roster request"),
                    ),
                )
                    .into_response(),
                Err(error) => (
                    StatusCode::BAD_GATEWAY,
                    peer::client::transport_failed(peer, format!("{error:#}")).await,
                )
                    .into_response(),
            }
        }
        fleet::Route::UnknownDaemon { daemon_id } => (
            StatusCode::BAD_GATEWAY,
            fleet::unknown_daemon(daemon_id, &rejects),
        )
            .into_response(),
    }
}

/// The read routes of the workbench: identity, about, agents and repos.
pub(crate) fn read_routes(s: &RouterShared) -> Router {
    let identity = s.identity.clone();
    let agents_peers = s.peers_dir.clone();
    let agents_daemon_id = s.daemon_id.clone().unwrap_or_default();
    let roster_locator = Arc::clone(&s.roster_locator);
    let bound_port = s.bound_port;
    Router::new()
        .route(
            "/api/identity",
            get(move || std::future::ready(identity_route(identity.current()))),
        )
        .route("/api/about", get(about_route))
        .route(
            "/api/agents",
            get(move |query: Query<AgentsQuery>| {
                agents_route(
                    query,
                    agents_peers.clone(),
                    agents_daemon_id.clone(),
                    Arc::clone(&roster_locator),
                    bound_port,
                )
            }),
        )
        .route(
            "/api/repos",
            get({
                let p = s.registry_path.clone();
                let memo = Arc::clone(&s.heal_memo);
                let facts = Arc::clone(&s.repo_facts);
                let pushes = s.pushes.clone();
                move || repos_route(p, memo, facts, pushes)
            }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn the_roster_route_reads_versions_off_the_async_worker() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        let locator: AgentLocator = Arc::new(move |_| {
            recorder.lock().unwrap().push(std::thread::current().id());
            None
        });
        agents_route(
            Query(AgentsQuery { repo: None }),
            PathBuf::new(),
            String::new(),
            locator,
            0,
        )
        .await;
        let seen = seen.lock().unwrap();
        assert!(!seen.is_empty(), "the locator never ran");
        assert!(
            seen.iter().all(|id| *id != std::thread::current().id()),
            "the roster was built on the async worker"
        );
    }
}
