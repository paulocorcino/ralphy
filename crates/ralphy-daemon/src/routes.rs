//! The daemon's HTTP surface: the router, the auth guard over every route,
//! and the helpers the route handlers share. The handlers live in one module
//! per URL space, and each of those modules registers its own routes
//! (`<area>_routes`); the router merges them.
// D7 of the lint plan: production code here parses outside data; indexing must not panic.
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;

use crate::mux::{ChannelSender, WriterClosed};
use crate::process_registry::survey;
use crate::protocol::{Command, Frame};
use crate::update_job::UpdateJobs;
use crate::StorePaths;
use crate::{fleet, identity, peer, protocol, rekey, session, watch};

mod api_attention;
mod api_audit;
mod api_cloud_storage;
mod api_command;
mod api_consoles;
mod api_containers;
mod api_daemon;
mod api_desk;
mod api_file_bytes;
mod api_fleet;
mod api_idle;
mod api_neighbor;
mod api_peer;
mod api_quota;
mod api_read;
mod api_release;
mod api_security;
mod api_sessions;
mod api_setup;
mod api_shell_env;
mod api_stall;
mod api_telegram;
mod api_update;
mod api_updates;
mod api_usage;
mod audit_layer;
mod dependencies;
mod guard;
mod headers;
mod presence;
mod preview;
mod route_counts;
mod session_target;
mod shared;
mod store_wiring;
mod ui_asset;
mod ws_command;
mod ws_session;
mod ws_tree;

pub(crate) use api_attention::*;
pub(crate) use api_audit::*;
pub(crate) use api_cloud_storage::*;
pub(crate) use api_command::*;
pub(crate) use api_consoles::*;
pub(crate) use api_containers::*;
pub(crate) use api_daemon::*;
pub(crate) use api_desk::*;
pub(crate) use api_file_bytes::*;
pub(crate) use api_fleet::*;
pub(crate) use api_neighbor::*;
pub(crate) use api_peer::*;
pub(crate) use api_quota::*;
pub(crate) use api_read::*;
pub(crate) use api_release::*;
pub(crate) use api_security::*;
pub(crate) use api_sessions::*;
pub(crate) use api_setup::*;
pub(crate) use api_shell_env::*;
pub(crate) use api_stall::*;
pub(crate) use api_telegram::*;
pub(crate) use api_update::*;
pub(crate) use api_updates::*;
pub(crate) use api_usage::*;
pub(crate) use audit_layer::*;
pub(crate) use dependencies::*;
pub(crate) use guard::*;
#[cfg(test)]
pub(crate) use headers::{content_security_policy, inline_script_bodies};
pub(crate) use presence::*;
pub(crate) use preview::*;
pub(crate) use shared::RouterShared;
use store_wiring::{open_desk, spawn_watch_stores, store_audit};
pub(crate) use store_wiring::{spawn_watch_sub_sweep, store_identity};
pub(crate) use ui_asset::*;
pub(crate) use ws_command::*;
pub(crate) use ws_session::*;
pub(crate) use ws_tree::*;

/// Capacity of the shared run-exit ring (ONE buffer for all `changes`
/// channels, not one each). A subscriber that falls behind it just skips
/// ahead — the browser's re-read is idempotent — so this bounds memory rather
/// than correctness.
pub(crate) const RUN_EXIT_CAP: usize = 32;

/// The search for daemons on the ports `ports`, or on the ports beside `bound_port`.
fn neighbor_search(
    ports: Option<Vec<u16>>,
    bound_port: u16,
) -> Arc<crate::neighbors::NeighborSearch> {
    let ports = ports.unwrap_or_else(|| crate::neighbors::ports_to_ask(bound_port));
    Arc::new(crate::neighbors::NeighborSearch::new(ports))
}

/// One session manager per router, for its lifetime (the tmux model, #166);
/// production builds one router. Its id record sits beside `repos.toml`.
fn session_manager(
    registry_path: &Path,
    console_launcher: Option<PathBuf>,
) -> session::SessionManager {
    let sessions =
        session::SessionManager::continuing(registry_path.with_file_name("daemon-session-id"));
    match console_launcher {
        Some(launcher) => sessions.with_launcher(launcher),
        None => sessions,
    }
}

/// The peers of `peers_dir`, dialed as this daemon, on the one set of shared
/// subscriptions of the daemon.
fn store_peers(
    peers_dir: PathBuf,
    (bound_port, identity): (u16, &identity::LiveIdentity),
) -> peer::subscription::StorePeers {
    let daemon_id = identity.current().map(|i| i.id.to_string());
    let me = peer::client::SelfRef {
        port: bound_port,
        daemon_id: daemon_id.as_deref().unwrap_or(""),
    };
    peer::subscription::StorePeers::new(peers_dir, me)
}

/// The container engines of the daemon of `store`; a page also hears of those of `peers`.
fn containers_with(
    peers: &peer::subscription::StorePeers,
    store: &Path,
    engines: ralphy_containers::EngineSearch,
    ending: crate::containers::Ending,
) -> Arc<crate::containers::Containers> {
    crate::containers::Containers::with_peers(store, engines, Some(peers.clone()), ending)
}

/// The router, the push bus its `/ws` relays, and the cloud claim on this daemon.
fn build_router(
    identity: identity::LiveIdentity,
    registry_path: PathBuf,
    (usage_dir, stores): (PathBuf, StorePaths),
    (start, attention_every): (Instant, Duration),
    (shutdown, dependencies, console_launcher): Wiring,
) -> (
    Router,
    tokio::sync::broadcast::Sender<Push>,
    crate::main_claim::SharedClaim,
) {
    let RouterDependencies {
        auth,
        roster_locator,
        page_sockets,
        neighbor_ports,
        quota_tick,
        cloud_storage,
        engines,
        operations,
    } = dependencies;
    let sessions = session_manager(&registry_path, console_launcher);
    let desk_path = open_desk(&registry_path, &sessions);
    // The peer store (ADR-0052 §3) is a sibling directory of `repos.toml`,
    // derived the same way as `desk_path`.
    let peers_dir = registry_path.with_file_name("peers");
    // The `(slug, remote)` pairs `/api/repos` has already handed to the
    // registrar this router lifetime (ADR-0036 amendment 2026-09-16): a hash
    // key whose remote yields no forge slug must not respawn on every page.
    let heal_memo = rekey::heal_memo();
    // The live file-tree watcher (#196) is shared across every tree
    // connection for this router's lifetime — same ownership model as `sessions`,
    // constructed here (NOT a `router` param) so the `router` signature holds.
    let watchers = Arc::new(watch::WatcherManager::new(watch::MAX_WATCHES));
    let peer_watch_subs = Arc::new(fleet::watchsub::WatchSubs::new(Arc::clone(&watchers)));
    // Where `/api/release` reads what the watch cached: the same sibling rooting
    // `desk.toml` uses, so a scratch store keeps its own. The watch itself is
    // spawned by `serve`, never here — a router built in a test must not reach
    // the network, nor write a cache into whatever directory it was built from.
    let release_store = registry_path.parent().map(Path::to_path_buf);
    spawn_watch_sub_sweep(&peer_watch_subs);
    // The run-completion nudge bus (#310, ADR-0036 amendment): the Spawn path
    // sends the repo slug of every dispatched child that exits, and every
    // `changes` channel relays it as `changes.dirty`. Daemon-wide and
    // subscription-free — same ownership model as `watchers`, so the public
    // `router` signature holds.
    let run_exits = tokio::sync::broadcast::channel::<String>(RUN_EXIT_CAP).0;
    // The push bus of the shown facts the daemon owns (ADR-0070 D2): every
    // `/ws` relays it. Daemon-wide, like `run_exits`.
    let pushes = tokio::sync::broadcast::channel::<Push>(PUSH_CAP).0;
    route_counts::start(&shutdown);
    let repo_facts = crate::repo_facts::flight_pushing_to(&pushes);
    spawn_watch_stores(
        &[&registry_path, &peers_dir],
        &pushes,
        &repo_facts,
        &shutdown,
    );
    let audit = store_audit(&registry_path, &pushes);
    let store_peers = store_peers(peers_dir.clone(), (auth.bound_port(), &identity));
    let ending = crate::containers::Ending::new(shutdown.clone(), operations);
    let containers = containers_with(&store_peers, &store_dir(&peers_dir), engines, ending);
    let sessions = sessions_with(sessions, &audit, &containers);
    let push_bus = pushes.clone();
    let shared = RouterShared {
        runs: crate::attention::tick::Runs::default(),
        machine: crate::machine::Machine::start_native(store_peers, Arc::downgrade(&sessions)),
        daemon_id: identity.current().map(|i| i.id.to_string()),
        identity,
        environment: peer::detect_environment(),
        bound_port: auth.bound_port(),
        registry_path,
        host_updates: UpdateJobs::resumed(&store_dir(&peers_dir), &push_bus),
        peer_join: Arc::new(peer::join::PeerJoin::new(peers_dir.clone())),
        peers_dir,
        desk_path,
        usage_dir,
        stores,
        release_store,
        start,
        shutdown,
        auth: Arc::clone(&auth),
        roster_locator,
        sessions,
        watchers,
        peer_pollers: Arc::default(),
        peer_watch_subs,
        // The last repo list and environment label each peer actually served,
        // remembered for this router's lifetime so an unreachable peer's rows stay
        // listed under the same header (ADR-0052 §5: marked, never removed). NOT a
        // background poller and NOT persisted: it is written only by a SUCCESSFUL
        // probe inside a request, so liveness is still computed fresh on every
        // `/api/fleet` — only "last known" is remembered.
        peer_repo_cache: PeerRepoCache::default(),
        heal_memo,
        run_exits,
        pushes,
        audit: Arc::clone(&audit),
        presence: crate::presence_board::Shared::default(),
        telegram_claim: crate::telegram_state::SharedClaim::default(),
        cloud_claim: crate::main_claim::SharedClaim::default(),
        page_sockets,
        attention_every,
        neighbors: neighbor_search(neighbor_ports, auth.bound_port()),
        quota: Arc::default(),
        usage_scan: Arc::new(UsageFlight::new(Duration::ZERO)),
        usage_memo: Arc::default(),
        repo_facts,
        cloud_storage,
        cloud_now: peer::cloud_sender::SendNow::default(),
        containers,
    };
    survey::resume(&shared.sessions, &store_dir(&shared.peers_dir));
    crate::auto_sleep::resume(&shared.sessions, &store_dir(&shared.peers_dir));
    // Its cookie key lives in this process only (ADR-0102 D5); the setup
    // routes and the setup gate share it.
    let setup_key = SetupKey::mint();
    let guard_state = guard_state(&shared, &setup_key);
    spawn_automatic_start(&shared);
    let router = area_routes(&shared, setup_key, quota_tick)
        .fallback(ui_asset)
        // Inside the guard: only requests the guard let through are recorded.
        .layer(axum::middleware::from_fn_with_state(
            AuditLayerState {
                audit,
                device_cookie: auth.cookie_names().device.clone(),
            },
            audit_layer,
        ))
        .layer(axum::middleware::from_fn(route_counts::count_layer))
        // The auth guard wraps EVERY route above — the API handlers, every
        // WS upgrade, and the UI fallback — so a network bind rejects an
        // unauthenticated request before it reaches any handler or upgrade.
        .layer(axum::middleware::from_fn_with_state(
            guard_state,
            require_auth_with_setup,
        ))
        // Outermost, so the security headers ride every response the guard
        // lets through AND every refusal it writes itself (audit F3).
        .layer(axum::middleware::map_response_with_state(
            auth,
            headers::security_headers,
        ));
    (router, push_bus, Arc::clone(&shared.cloud_claim))
}

/// What the auth guard reads on each request.
fn guard_state(shared: &RouterShared, setup_key: &SetupKey) -> GuardState {
    GuardState {
        auth: Arc::clone(&shared.auth),
        setup: setup_gate::SetupGate::new(
            setup_store(&shared.registry_path),
            setup_key.clone(),
            shared.daemon_id.clone(),
        ),
    }
}

/// The routes of every area, merged.
fn area_routes(shared: &RouterShared, setup_key: SetupKey, quota_tick: bool) -> Router {
    Router::new()
        .merge(read_routes(shared))
        .merge(file_bytes_routes(shared))
        .merge(usage_routes(shared))
        .merge(release_routes(shared))
        .merge(peer_routes(shared))
        .merge(fleet_routes(shared))
        .merge(host_updates_routes(shared))
        .merge(presence_routes(shared))
        .merge(session_routes(shared))
        .merge(start_routes(shared))
        .merge(console_routes(shared))
        .merge(attention_routes(shared))
        .merge(desk_routes(shared))
        .merge(command_http_routes(shared))
        .merge(security_routes(shared))
        .merge(setup_routes(shared, setup_key))
        .merge(audit_routes(shared))
        .merge(stall_routes(shared))
        .merge(telegram_routes(shared))
        .merge(shell_env_routes(shared))
        .merge(preview_routes(shared))
        .merge(neighbor_routes(shared))
        .merge(quota_routes(shared, quota_tick))
        .merge(cloud_storage_routes(shared))
        .merge(containers_routes(shared))
        .merge(daemon_routes())
}

/// The session manager with its audit log and the cleanup of its shells in containers,
/// registered so a clean stop saves its screens. It ends the shells of an earlier daemon.
fn sessions_with(
    sessions: session::SessionManager,
    audit: &Arc<crate::audit::Audit>,
    containers: &Arc<crate::containers::Containers>,
) -> Arc<session::SessionManager> {
    let sessions = sessions
        .with_audit(Arc::clone(audit))
        .with_shell_cleanup(containers.shell_cleanup());
    let sessions = Arc::new(sessions);
    crate::serve::save_at_stop(&sessions);
    sessions.end_left_shells();
    sessions
}

/// Seconds since the Unix epoch. A backward clock (`SystemTime` before epoch)
/// yields `0`, which only makes cookies look more expired — fail closed.
pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn encode_query_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            #[expect(
                clippy::let_underscore_must_use,
                reason = "writing to a String cannot fail"
            )]
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// The wire bytes of one `Frame::Command`.
fn command_bytes(id: u64, verb: &str, payload: serde_json::Value) -> Vec<u8> {
    protocol::encode(&Frame::Command(Command {
        id,
        verb: verb.to_owned(),
        payload,
    }))
}

/// Queue one command frame on a channel of the socket's writer. Fails when
/// the writer has ended: the socket is closed.
pub(crate) async fn send_command_on(
    out: &ChannelSender,
    id: u64,
    verb: &str,
    payload: serde_json::Value,
) -> Result<(), WriterClosed> {
    out.send(command_bytes(id, verb, payload)).await
}

/// Run one blocking filesystem read off the tokio runtime, the same rule
/// `collect_config` follows for a spawn (ADR-0036 §2). The `tree` reads are
/// synchronous `read_dir`/`read` calls, and on Windows a cold directory behind a
/// virus scanner answers in tens of milliseconds — long enough that running them
/// inline parked a runtime worker and stalled every OTHER socket served by it,
/// including the ones the same click had just opened.
///
/// `None` means the blocking task did not complete (it panicked, or was
/// cancelled). That is not the same as a refused read, so the callers surface it
/// as its own reason rather than borrowing "not found", which would tell the
/// operator a file is absent when the truth is that we failed to look.
pub(crate) async fn blocking_read<T, F>(f: F) -> Option<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f).await.ok()
}
