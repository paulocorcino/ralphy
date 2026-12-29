//! The foreground listener: bind, announce this daemon to its peers, serve
//! until the shutdown signal (docs/adr/0032, ADR-0052 §3).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};

use crate::routes::{
    poll_releases, router_hosting_consoles, RouterDependencies, RELEASE_POLL_EVERY,
};
use crate::{auth, epoch, identity, mux, pidfile, registry, sealed, session, shutdown_mark, usage};
use crate::{bind_addr, DaemonConfig, StorePaths};

mod listen;
mod peers;
#[cfg(windows)]
mod session_end;
#[cfg(unix)]
pub mod socket;
mod stop;

use listen::serve_until_stopped;
#[cfg(test)]
use listen::{serve_listeners, SOCKETS_WAIT};
pub(crate) use peers::announce_peer;
#[cfg(test)]
pub(crate) use peers::announced_descriptor;
use peers::{spawn_peer_tasks, spawn_reannounce};
#[cfg(test)]
pub(crate) use stop::announce_stop;
pub(crate) use stop::{request_stop, save_after_the_drain, save_at_stop, CONTAINERS_WAIT};
#[cfg(test)]
pub(crate) use stop::{save_for_the_next_start, shutdown_signal};
use stop::{sessions_of_the_stop, spawn_shutdown_fanout};

pub(crate) async fn serve(
    config: DaemonConfig,
    env_token: Option<String>,
    console_launcher: Option<PathBuf>,
) -> Result<()> {
    let DaemonConfig {
        allowed_hosts,
        peer_stores,
        tokens_in_settings,
        ..
    } = config;
    let addr = bind_addr(config.bind, config.port);
    // Captured at daemon start so every presence heartbeat reports process
    // uptime, not per-connection age.
    let start = Instant::now();
    // Fired when the operator asks the daemon to stop. Every `/ws` presence loop
    // watches this so a held-open connection cannot stall graceful shutdown.
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let store = auth::store_dir().ok();
    // Held for the life of the process: one daemon owns each store.
    let _store_lock = store.as_deref().map(own_store).transpose()?;
    // Both listeners are bound before anything that depends on them: the pid
    // file, the announce, the auth state and the tunnels.
    let bound = tokio::net::TcpListener::bind(addr).await;
    #[cfg(unix)]
    let (tcp, socket) = bind_unix(bound, addr, store.as_deref())?;
    #[cfg(not(unix))]
    let tcp = Some(bound.with_context(|| format!("binding the daemon listener on {addr}"))?);
    // Log the *bound* address, not the requested one, so a future `port: 0`
    // (OS-assigned) still reports something a browser can open. A daemon that
    // serves only its socket keeps the requested address as a nominal one: the
    // auth state, the self-dial gate and the tunnels key on its port.
    let addr = match &tcp {
        Some(listener) => listener.local_addr().context("reading the bound address")?,
        None => addr,
    };
    #[cfg(unix)]
    let socket_path = socket.as_ref().map(|socket| socket.path().to_path_buf());
    #[cfg(not(unix))]
    let socket_path: Option<PathBuf> = None;
    log_listening(addr, tcp.is_some(), socket_path.as_deref());

    // Resolve the own binary now, while it is still the file this daemon
    // runs: a later first read can name a file replaced since.
    crate::dispatch::ralphy_exe();
    // The hook check runs the hook program and may take seconds, so it is
    // not awaited: the listener starts without it.
    drop(tokio::task::spawn_blocking(
        crate::agent_state::run_start_check,
    ));
    // Held to the end of this function: every return, an error included,
    // clears the pid file.
    let _pidfile = store.as_deref().map(|dir| {
        write_pidfile(dir);
        PidfileGuard(dir.to_path_buf())
    });

    // The release watch (ADR-0056 §6). A daemon-lifetime concern, so it lives
    // here and not in `router`: a router is also built by tests, and this task
    // reaches the network and writes a cache.
    if let Some(dir) = store.clone() {
        tokio::spawn(poll_releases_until_stop(dir, shutdown_rx.clone()));
    }

    let id = load_identity();
    let live = identity::LiveIdentity::new(id.clone(), identity::daemon_toml_path()?);
    // Resolve the effective access token, then the bind policy. INVARIANT:
    // `for_bind` returns Err and aborts startup on a non-loopback bind with no
    // token — the daemon must never begin serving an unauthenticated network
    // socket (ADR-0032 §4).
    // `run` read the env token and removed it from the environment before
    // the runtime started.
    let token_from_env = env_token.as_deref().is_some_and(|token| !token.is_empty());
    let token = seal_then_read_token(
        store.as_deref(),
        (&tokens_in_settings, &peer_stores),
        addr,
        env_token,
    )?;
    let daemon_id = id.as_ref().map(|i| i.id.to_string());
    let given = (token, token_from_env);
    let auth_state = boot_auth(addr, given, &allowed_hosts, daemon_id.as_deref())?;
    // Announce this daemon into every peer store (ADR-0052 §3). Done AFTER the
    // listener is bound so the descriptor carries the BOUND port — an OS-assigned
    // port (`--port 0`) is announced correctly, never the requested one — and
    // AFTER the auth state boots, so announcing REUSES the token this daemon asks
    // for (`token_now`; the env credential when the store has none) and mints only
    // when there is none. Minting first would displace a `RALPHY_DAEMON_TOKEN` env credential.
    // INVARIANT: a store that cannot be written logs and is skipped — announcing
    // must never abort a listener that is already serving.
    // A daemon that serves only its socket announces nothing: a descriptor
    // carries a TCP port, and the port belongs to another daemon.
    if !peer_stores.is_empty() && tcp.is_some() {
        announce_peer(&peer_stores, id.as_ref(), addr, auth_state.token_now());
        spawn_reannounce(&live, peer_stores, addr, std::sync::Arc::clone(&auth_state));
    }

    // Resolve the registry path once and hand it to the router. `/api/repos`
    // reads it FRESH from disk on each request, so the resident daemon sees
    // writes made by separate `ralphy run` processes (ADR-0032).
    let registry_path = registry::repos_toml_path()?;
    crate::vault::start_capture(&registry_path);
    if let (Some(storage), Some(store)) = (&config.cloud_storage, registry_path.parent()) {
        let host = crate::vault::host_name();
        crate::vault::start_cloud_sends(std::sync::Arc::clone(storage), store, host);
    }
    crate::worktree_gc::start(registry_path.clone());
    // The keepalives and the tunnels are children like any other: `run`
    // removed every secret from the environment before this function began.
    // The first resolve runs in the background: the listener does not wait for it.
    drop(tokio::task::spawn_blocking(
        crate::shell_env::start_background,
    ));
    spawn_peer_tasks(
        registry_path.with_file_name("peers"),
        daemon_id.clone(),
        addr.port(),
    );
    let usage_dir = usage::usage_dir_path()?;
    let stores = usage_stores()?;
    let stop = shutdown_rx.clone();
    let ((page_sockets, sockets), (operations, operations_left)) = (mux::tracked(), mux::tracked());
    // Only the daemon reads the plan quota on a tick (ADR-0098 D4).
    let dependencies = RouterDependencies {
        page_sockets,
        quota_tick: true,
        cloud_storage: config.cloud_storage,
        engines: crate::containers::of_this_machine(),
        operations,
        ..RouterDependencies::of(auth_state)
    };
    let app = router_hosting_consoles(
        live,
        registry_path,
        (usage_dir, stores),
        (start, crate::attention::tick::EVERY),
        (shutdown_rx, dependencies, console_launcher),
    );
    hear_the_stop(shutdown_tx, store.clone());
    serve_then_save(
        tcp,
        #[cfg(unix)]
        socket,
        app,
        (stop, sockets, operations_left),
        // Held past the drain, which drops the router: the save needs the manager.
        (sessions_of_the_stop(), store.as_deref()),
    )
    .await?;
    tracing::info!("daemon stopped");
    Ok(())
}

/// Take the store for this process. The mark of a shutdown has done its work
/// when a daemon runs again.
fn own_store(store: &Path) -> Result<std::fs::File> {
    let lock = pidfile::own_store(store)?;
    shutdown_mark::clear_in(store);
    Ok(lock)
}

/// Wait for each thing that ends the daemon: a request to stop, and on Windows
/// the end of the session.
fn hear_the_stop(shutdown_tx: tokio::sync::watch::Sender<bool>, store: Option<PathBuf>) {
    spawn_shutdown_fanout(shutdown_tx);
    #[cfg(windows)]
    if let Some(store) = store {
        session_end::listen(move || stop::end_with_the_session(&store));
    }
    #[cfg(not(windows))]
    drop(store);
}

/// The live auth state: it validates the network-bind-needs-a-token invariant and computes the
/// first policy. A security toggle rebuilds the policy in place, with no restart (ADR-0032
/// amendment §A). `token` comes with whether the operator gave it in the environment.
fn boot_auth(
    addr: SocketAddr,
    (token, from_env): (Option<String>, bool),
    allowed_hosts: &[String],
    daemon_id: Option<&str>,
) -> Result<std::sync::Arc<auth::AuthState>> {
    // Mixed into every cookie, so a bump is an instant, total logout (amendment §B). Persisted
    // beside the token.
    let session_epoch = epoch::SessionEpoch::load(epoch::epoch_path()?)?;
    let given = token.clone().filter(|_| from_env);
    let state = auth::AuthState::boot(addr, token, session_epoch, allowed_hosts, daemon_id)?;
    state.set_token_from_env(given.as_deref());
    Ok(state)
}

/// The token the daemon starts with. The first sealing runs before this first read of a login
/// secret, because it writes each one again.
fn seal_then_read_token(
    store: Option<&Path>,
    (in_settings, peer_stores): (&[sealed::TokenInSettings], &[PathBuf]),
    addr: SocketAddr,
    env_token: Option<String>,
) -> Result<Option<String>> {
    if let Some(store) = store {
        prepare_store(store, in_settings, peer_stores);
    }
    auth::token_at_boot(addr.ip(), env_token)
}

/// The Windows account can only protect a store key when its Ralphy is known before the sealing.
pub(crate) fn prepare_store(
    store: &Path,
    in_settings: &[sealed::TokenInSettings],
    peer_stores: &[PathBuf],
) {
    if let Some(peer_store) = peer_stores.first() {
        keep_windows_folder(store, peer_store);
    }
    seal_store(store, in_settings);
}

/// In WSL, the store key can be protected by the Windows account, whose Ralphy is found through
/// the first peer store. A failure leaves the folder that was kept before.
fn keep_windows_folder(store: &Path, peer_store: &Path) {
    if let Err(e) = sealed::keep_windows_folder(store, peer_store) {
        tracing::warn!(error = %format!("{e:#}"), "the folder of Ralphy on Windows is not kept");
    }
}

/// Run what is left of the first sealing. A failure never stops the daemon here: the login
/// policy, computed next, decides whether it can start without the secret.
fn seal_store(store: &Path, in_settings: &[sealed::TokenInSettings]) {
    let first = sealed::first_sealing(store, in_settings);
    sealed::keep_standing(store, &first);
    let sealed::FirstSealing {
        level,
        closed,
        undone,
    } = first;
    match level {
        Ok(level) => tracing::debug!(?level, "the store key opens"),
        Err(e) => tracing::warn!(error = %e, "the secrets of this store cannot be sealed"),
    }
    for error in closed {
        tracing::warn!(%error, "a secret is not sealed yet; the next start tries again");
    }
    for error in undone {
        let error = format!("{error:#}");
        tracing::warn!(
            error,
            "a step of the first sealing failed; the next start tries again"
        );
    }
}

/// Serve until the stop, wait for the operations on containers and the shells in them, then
/// save the screen of each console of `sessions`: after the drain, before the trees end
/// with this process (ADR-0083 D6).
async fn serve_then_save(
    tcp: Option<tokio::net::TcpListener>,
    #[cfg(unix)] socket: Option<socket::BoundSocket>,
    app: axum::Router,
    (stop, sockets, operations): (tokio::sync::watch::Receiver<bool>, mux::Drain, mux::Drain),
    (sessions, store): (
        Option<std::sync::Arc<session::SessionManager>>,
        Option<&Path>,
    ),
) -> Result<()> {
    let in_containers = async {
        let shells = async {
            if let Some(sessions) = &sessions {
                sessions.end_shells().await;
            }
        };
        // An operation ends in this time by itself, and logs that it was cut.
        tokio::join!(shells, operations.wait(CONTAINERS_WAIT));
    };
    serve_until_stopped(
        tcp,
        #[cfg(unix)]
        socket,
        app,
        (stop, sockets),
        in_containers,
    )
    .await?;
    if let Some(sessions) = sessions {
        save_after_the_drain(&sessions, store);
    }
    Ok(())
}

/// Say where the daemon listens, and warn once when its TCP listener is not
/// on loopback.
fn log_listening(addr: SocketAddr, tcp_bound: bool, socket_path: Option<&Path>) {
    if tcp_bound {
        tracing::info!(%addr, "daemon listening — open http://{addr} (Ctrl+C to stop)");
    }
    if let Some(path) = socket_path {
        tracing::info!(path = %path.display(), "daemon listening on its socket");
    }
    if tcp_bound && !addr.ip().is_loopback() {
        // TLS-aware, not TLS-enforcing (ADR-0032 §4 and its audit amendment):
        // the daemon never terminates TLS, and never refuses the bind either —
        // it says so once, where the operator who chose the bind will read it.
        tracing::warn!(
            %addr,
            "this listener speaks plain HTTP — put it behind a TLS front \
             (dev tunnel, ngrok) or a tailnet"
        );
    }
}

/// Record which process is serving, so `ralphy daemon restart` can end it —
/// there is no other way to name it (ADR-0056 §8). Advisory, never a lock: a
/// failure to write it must not stop a daemon that is otherwise ready.
fn write_pidfile(dir: &Path) {
    // The invocation, not just the pid: a daemon started with `--port 8080`
    // must come back on 8080, not on the default. And the program, so a
    // restart can tell this daemon from whatever reused its number after a
    // crash or a reboot (ADR-0056 §8).
    let args: Vec<String> = std::env::args().skip(1).collect();
    match std::env::current_exe() {
        Ok(exe) => {
            if let Err(e) = pidfile::write_in(dir, std::process::id(), &exe, &args) {
                tracing::warn!(error = %e, "could not record the daemon pid");
            }
        }
        Err(e) => tracing::warn!(
            error = %e,
            "could not resolve this executable; not recording a pid a restart cannot verify"
        ),
    }
}

/// Clears the pid file in its store when dropped, while the file still names
/// this process. It stays when a shutdown ends the daemon: the next start of
/// the tray reads the arguments from it. A removal that fails is logged by `pidfile::clear_in`.
struct PidfileGuard(PathBuf);

impl Drop for PidfileGuard {
    fn drop(&mut self) {
        if !shutdown_mark::is_set_in(&self.0) {
            pidfile::clear_own_in(&self.0, std::process::id());
        }
    }
}

/// Poll the releases now and every [`RELEASE_POLL_EVERY`] after, until the
/// daemon stops.
async fn poll_releases_until_stop(
    dir: PathBuf,
    mut release_shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let mut interval = tokio::time::interval(RELEASE_POLL_EVERY);
    // The first tick is immediate: a daemon that has just come back on a
    // new build should not wait six hours to learn what it is.
    loop {
        tokio::select! {
            _ = release_shutdown.changed() => break,
            _ = interval.tick() => {}
        }
        let dir = dir.clone();
        // `ureq` is blocking, and this reactor drives every terminal.
        if let Err(e) = tokio::task::spawn_blocking(move || poll_releases(&dir)).await {
            // A panic in the poll, or a pool refusing the task at
            // shutdown: the loop keeps ticking either way, so the only
            // way to notice a cache that stopped refreshing is to say so.
            tracing::warn!(error = %e, "the release poll did not complete");
        }
    }
}

/// This daemon's identity, or none when it has none or it cannot be read.
fn load_identity() -> Option<identity::Identity> {
    // Log a load failure rather than masking a corrupt daemon.toml as
    // "un-baptized" — the operator needs to see the real fault, not a silent
    // fall-through to no-identity.
    let id = match identity::load_current() {
        Ok(id) => id,
        Err(e) => {
            tracing::warn!(error = %e, "failed to load daemon identity; serving without one");
            None
        }
    };
    if id.is_none() {
        tracing::info!("daemon has no identity yet — `ralphy daemon` names it when it starts");
    }
    id
}

/// Where the usage store of each agent lives on this machine.
fn usage_stores() -> Result<StorePaths> {
    Ok(StorePaths {
        claude_projects_dir: usage::claude_projects_dir_path()?,
        codex_dir: usage::codex_dir_path()?,
        opencode_db: usage::opencode_db_path()?,
        kimi_dir: usage::kimi_dir_path()?,
        kimi_code_dir: usage::kimi_code_dir_path()?,
        kimi_owned_home: ralphy_proc_util::kimi::owned_home()?,
        copilot_db: usage::copilot_db_path()?,
        cursor_dir: usage::cursor_dir_path()?,
        antigravity_root: usage::antigravity_root_path()?,
        telegram_config: telegram_config(),
    })
}

/// The Telegram config in the store, after the one-time copy of the old file.
/// A store whose path cannot be resolved sends no Telegram message; the
/// daemon still starts.
fn telegram_config() -> PathBuf {
    use crate::telegram_state::legacy::{take_legacy_config, Moved};
    match take_legacy_config() {
        Ok(Moved::Copied) => tracing::info!("copied the Telegram config into the daemon store"),
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "the old Telegram config could not be copied"),
    }
    crate::telegram_state::config_path().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "no Telegram config path; no Telegram message is sent");
        PathBuf::new()
    })
}

/// Bind the daemon socket next to the TCP result. A busy port with the
/// require-token marker leaves the daemon on its socket alone (#518, M4); a
/// daemon with neither listener keeps the TCP error.
#[cfg(unix)]
fn bind_unix(
    bound: std::io::Result<tokio::net::TcpListener>,
    addr: SocketAddr,
    store: Option<&Path>,
) -> Result<(Option<tokio::net::TcpListener>, Option<socket::BoundSocket>)> {
    if let Err(e) = &bound {
        // A marker that cannot be read counts as absent: the TCP error stays.
        let marker =
            store.is_some_and(|dir| matches!(auth::require_token_enabled_in(dir), Ok(true)));
        if socket::tcp_bind_failure_is_fatal(e.kind(), marker) {
            return bound
                .map(|_| (None, None))
                .with_context(|| format!("binding the daemon listener on {addr}"));
        }
    }
    let socket = match store {
        Some(dir) => socket::bind(dir)?,
        None => None,
    };
    match (bound, socket) {
        (Ok(tcp), socket) => Ok((Some(tcp), socket)),
        (Err(e), None) => Err(e).with_context(|| format!("binding the daemon listener on {addr}")),
        (Err(e), Some(socket)) => {
            tracing::warn!(
                error = %e,
                "port {} is in use; this daemon serves only its socket",
                addr.port()
            );
            Ok((None, Some(socket)))
        }
    }
}

#[cfg(test)]
mod tests;
