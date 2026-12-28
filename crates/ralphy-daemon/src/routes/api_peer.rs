//! `/api/peer/*`: the endpoints a PEER daemon calls on this one (ADR-0052).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Json;
use axum::Router;

use super::{execute_oneshot, OneshotRepo};
use super::{usage_local_route, RouterShared, UsageQuery};
use crate::{dispatch, fleet, identity, peer, protocol, registry, session, watch};

/// `GET /api/peer/hello`: the local fleet's version handshake (ADR-0052 §3) —
/// who this daemon is, which environment it runs in, and which peer protocol it
/// speaks. Cheap and side-effect-free, and deliberately NOT folded into
/// `/api/identity`, whose 404-when-un-baptized contract the browser depends on.
///
/// 404 when un-baptized, matching `/api/identity`: a daemon with no identity has
/// nothing a peer could key on.
pub(crate) fn peer_hello_route(
    identity: Option<identity::Identity>,
    environment: String,
) -> Response {
    #[derive(serde::Serialize)]
    struct HelloView {
        daemon_id: String,
        name: String,
        avatar: String,
        environment: String,
        protocol_version: u32,
    }
    match identity {
        Some(id) => Json(HelloView {
            daemon_id: id.id.to_string(),
            name: id.name,
            avatar: id.avatar,
            environment,
            protocol_version: peer::PEER_PROTOCOL_VERSION,
        })
        .into_response(),
        None => (StatusCode::NOT_FOUND, "no identity").into_response(),
    }
}

/// What a peer command reads: the repo registry, the peers folder and this daemon's id.
#[derive(Clone)]
pub(crate) struct PeerPaths {
    pub(crate) registry: PathBuf,
    pub(crate) peers: PathBuf,
    pub(crate) daemon_id: Option<String>,
    /// The storage provider of this daemon, for a relayed vault verb.
    pub(crate) cloud_storage: Option<Arc<dyn ralphy_cloud_storage::CloudStorage>>,
    /// The container engines of this machine, for a relayed Engine verb.
    pub(crate) containers: Arc<crate::containers::Containers>,
}

/// Execute a peer command against this daemon's local registry only.
///
/// The repo is a bare slug here. This boundary never routes again, which makes
/// proxy loops unrepresentable.
pub(crate) async fn peer_command_route(
    paths: PeerPaths,
    sessions: Arc<session::SessionManager>,
    who: super::audit_layer::SocketAudit,
    headers: axum::http::HeaderMap,
    Json(cmd): Json<protocol::Command>,
) -> Response {
    let (registry_path, daemon_id) = (&paths.registry, &paths.daemon_id);
    let Some(verb) = dispatch::Verb::from_query(&cmd.verb) else {
        return Json(serde_json::json!({
            "status": "error",
            "message": "unknown verb"
        }))
        .into_response();
    };
    who.record(verb, &cmd);
    // A relayed vault verb runs here, as far as its relay grant reaches (ADR-0092 D10a).
    let vault_reply = super::relayed_vault_reply(&paths, &cmd, verb, &headers).await;
    if let Some(reply) = vault_reply {
        return Json(reply).into_response();
    }
    if let Some(action) = verb.engine_action() {
        let own = (&*paths.containers, daemon_id.as_deref());
        let secret_ok = super::request_may_carry_a_secret(&headers);
        let reply = super::answer_a_relay(own, &cmd, action, (&who, secret_ok)).await;
        return Json(reply).into_response();
    }
    if verb.is_host() {
        let message = "a host command runs only on the daemon you are connected to";
        return Json(serde_json::json!({ "status": "error", "message": message })).into_response();
    }
    // A registry verb is served against this daemon's own disk; any `daemon`
    // in the payload is ignored, so it never routes again. A peer is never the operator.
    if verb.is_registry() {
        let caller = super::relay_caller(&paths.registry, &paths.peers, &cmd, &headers);
        let reply = super::ws_command::serve_registry(
            &cmd,
            verb,
            &paths.registry,
            daemon_id.as_deref(),
            caller,
        );
        return Json(reply.await).into_response();
    }
    if verb.effect_class() == dispatch::EffectClass::Spawn {
        return Json(serde_json::json!({
            "status": "error",
            "message": "a run is not federated yet"
        }))
        .into_response();
    }
    let slug = cmd
        .payload
        .get("repo")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let store = match registry::load_from(registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::warn!(error = %e, "failed to load repo registry for a peer command");
            return Json(serde_json::json!({
                "status": "error",
                "message": "repo registry unreadable"
            }))
            .into_response();
        }
    };
    let Some(entry) = store.entry(slug) else {
        return Json(serde_json::json!({
            "status": "error",
            "message": "unknown repo"
        }))
        .into_response();
    };
    let payload = execute_oneshot(
        verb,
        &cmd,
        OneshotRepo {
            slug,
            path: Path::new(&entry.path),
        },
        daemon_id.as_deref(),
        &sessions,
    )
    .await
    .unwrap_or_else(|| {
        serde_json::json!({
            "status": "error",
            "message": "a run is not federated yet"
        })
    });
    who.record_upload(verb, &cmd, &payload);
    Json(payload).into_response()
}

#[derive(serde::Deserialize)]
pub(crate) struct PeerTreePoll {
    pub(crate) sub: String,
    pub(crate) repo: String,
    pub(crate) paths: Vec<String>,
    pub(crate) runs: bool,
    pub(crate) timeout_ms: u64,
}

#[derive(serde::Deserialize)]
pub(crate) struct PeerTreeClose {
    pub(crate) sub: String,
}

/// Long-poll one buffered tree subscription against this daemon's local repo.
pub(crate) async fn peer_tree_poll_route(
    registry_path: PathBuf,
    subs: Arc<fleet::watchsub::WatchSubs>,
    Json(mut poll): Json<PeerTreePoll>,
) -> Response {
    // Timed from the TOP, not from the wait: the setup below (a registry read,
    // a watch) once cost 2.7 s while the log reported a punctual 25 000 ms wait,
    // which is how a caller deadline of 27 s came to look sufficient. What the
    // caller is waiting for is this whole function.
    let started = Instant::now();
    let store = match registry::load_from(&registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::warn!(
                path = %registry_path.display(),
                error = %format!("{e:#}"),
                "could not read the repo registry for a peer tree poll"
            );
            return Json(serde_json::json!({
                "status": "error",
                "message": "repo registry unreadable"
            }))
            .into_response();
        }
    };
    let Some(entry) = store.entry(&poll.repo) else {
        return Json(serde_json::json!({
            "status": "error",
            "message": "unknown repo"
        }))
        .into_response();
    };
    let root = Path::new(&entry.path);
    if poll.runs {
        let runstate = root.join(watch::RUNSTATE_REL);
        if let Err(e) = std::fs::create_dir_all(&runstate) {
            tracing::warn!(
                path = %runstate.display(),
                error = %e,
                "failed to create peer runstate watch directory"
            );
        }
        if !poll.paths.iter().any(|path| path == watch::RUNSTATE_REL) {
            poll.paths.push(watch::RUNSTATE_REL.to_owned());
        }
    }
    if let Err(e) = subscribe_off_reactor(&subs, &poll, root).await {
        tracing::warn!(error = %e, "refused a peer tree subscription");
        // NOT `{"dirty": []}`. A refusal dressed as "nothing changed" is answered
        // in milliseconds and re-posted at once; saying it is an error is what
        // puts the caller on its backoff instead.
        return Json(serde_json::json!({
            "status": "error",
            "message": format!("{e:#}")
        }))
        .into_response();
    }
    let (dirty, outcome) = subs
        .wait(
            &poll.sub,
            Duration::from_millis(poll.timeout_ms.min(25_000)),
        )
        .await;
    // The one line that makes a hot poll loop attributable without a packet
    // capture: WHY this long poll came back, and how long it actually held. A
    // healthy poll answers `timeout` after the full window, or `dirty`; anything
    // else answering in milliseconds is the caller spinning (2026-09-01).
    tracing::debug!(
        sub = %poll.sub,
        repo = %poll.repo,
        paths = poll.paths.len(),
        reason = outcome.as_str(),
        dirty = dirty.len(),
        took_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        "peer tree poll answered"
    );
    let dirty: Vec<serde_json::Value> = dirty
        .into_iter()
        .map(|(repo, path)| serde_json::json!({ "repo": repo, "path": path }))
        .collect();
    Json(serde_json::json!({ "dirty": dirty })).into_response()
}

/// Run [`fleet::watchsub::WatchSubs::subscribe`] on a blocking thread: it
/// resolves paths and starts OS watchers while it holds a std mutex, and the
/// reactor it would block also drives every console.
async fn subscribe_off_reactor(
    subs: &Arc<fleet::watchsub::WatchSubs>,
    poll: &PeerTreePoll,
    root: &Path,
) -> anyhow::Result<()> {
    let subs = Arc::clone(subs);
    let (sub, repo, paths) = (poll.sub.clone(), poll.repo.clone(), poll.paths.clone());
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || subs.subscribe(&sub, &repo, &root, &paths))
        .await
        .context("the tree subscription did not finish")?
}

pub(crate) fn peer_tree_close_route(
    subs: &fleet::watchsub::WatchSubs,
    Json(close): Json<PeerTreeClose>,
) -> Response {
    subs.close(&close.sub);
    Json(serde_json::json!({ "closed": true })).into_response()
}

/// `/api/peer/*`: the routes another daemon calls on this one.
pub(crate) fn peer_routes(s: &RouterShared) -> Router {
    Router::new()
        .route(
            "/api/peer/hello",
            get({
                let id = s.identity.clone();
                let env = s.environment.clone();
                move || std::future::ready(peer_hello_route(id.current(), env.clone()))
            }),
        )
        .route(
            "/api/peer/usage",
            get({
                let inputs = s.scan_inputs();
                let flight = Arc::clone(&s.usage_scan);
                let daemon_id = s.daemon_id.clone();
                move |q: Query<UsageQuery>| {
                    usage_local_route(
                        inputs.clone(),
                        Arc::clone(&flight),
                        daemon_id.clone(),
                        q.0.since,
                    )
                }
            }),
        )
        .route(
            "/api/peer/command",
            post({
                let paths = PeerPaths {
                    registry: s.registry_path.clone(),
                    peers: s.peers_dir.clone(),
                    daemon_id: s.daemon_id.clone(),
                    cloud_storage: s.cloud_storage.clone(),
                    containers: Arc::clone(&s.containers),
                };
                let sessions = Arc::clone(&s.sessions);
                let audit = Arc::clone(&s.audit);
                move |caller: Option<axum::Extension<super::audit_layer::Caller>>,
                      headers: axum::http::HeaderMap,
                      body: Json<protocol::Command>| {
                    let who = super::audit_layer::SocketAudit::of(Arc::clone(&audit), caller);
                    peer_command_route(paths.clone(), Arc::clone(&sessions), who, headers, body)
                }
            })
            // axum's 2 MB default refused a forwarded 4 MiB image paste.
            .layer(axum::extract::DefaultBodyLimit::max(
                crate::tree::MAX_COMMAND_BYTES,
            )),
        )
        .route(
            "/api/peer/file/bytes",
            get({
                let registry = s.registry_path.clone();
                move |q: Query<super::BytesQuery>, headers: axum::http::HeaderMap| {
                    super::serve_for_peer(registry.clone(), q.0, headers)
                }
            }),
        )
        .route(
            "/api/peer/preview",
            get({
                let registry = s.registry_path.clone();
                move |q: Query<super::BytesQuery>| {
                    super::serve_preview_for_peer(registry.clone(), q.0)
                }
            }),
        )
        .route(
            "/api/peer/tree/poll",
            post({
                let registry = s.registry_path.clone();
                let subs = Arc::clone(&s.peer_watch_subs);
                move |body: Json<PeerTreePoll>| {
                    peer_tree_poll_route(registry.clone(), Arc::clone(&subs), body)
                }
            }),
        )
        .route(
            "/api/peer/tree/close",
            post({
                let subs = Arc::clone(&s.peer_watch_subs);
                move |body: Json<PeerTreeClose>| {
                    std::future::ready(peer_tree_close_route(&subs, body))
                }
            }),
        )
        .merge(desk_records::desk_records_routes(s))
}

mod desk_records;
