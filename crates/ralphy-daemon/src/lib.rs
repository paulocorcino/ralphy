//! Ralphy's resident daemon (docs/adr/0032): a foreground HTTP listener bound
//! to localhost, serving the embedded workbench UI. This is the tracer bullet —
//! no sessions, no command vocabulary yet — but the shape is the decided one:
//! a library crate wired by `ralphy-cli`, the workspace's async runtime (tokio +
//! axum) confined here, runs reached only by spawning `ralphy` processes (never
//! by importing the core).

#![cfg_attr(
    test,
    expect(
        clippy::disallowed_methods,
        reason = "nextest runs each test in its own process, so a test may change its environment"
    )
)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use std::fmt::Write as _;

use anyhow::{Context, Result};
use axum::Router;
use include_dir::{include_dir, Dir};

/// The `expect` message of a `write!` to a `String`, which cannot fail.
pub(crate) const WRITE_TO_STRING: &str = "a write to a String does not fail";

/// `bytes` as lowercase hex, two characters per byte.
pub(crate) fn lower_hex<'a>(bytes: impl IntoIterator<Item = &'a u8>) -> String {
    let mut hex = String::new();
    for b in bytes {
        write!(hex, "{b:02x}").expect(WRITE_TO_STRING);
    }
    hex
}

pub mod agent_state;
pub mod assets;
mod attention;
pub(crate) mod audit;
pub mod auth;
mod auto_sleep;
pub mod automatic_start;
pub mod autostart;
pub mod checkout;
pub mod child_env;
pub mod clipboard;
pub mod confine;
mod console_settings;
mod containers;
pub mod cookie;
pub mod desk;
pub(crate) mod device;
pub mod dir_list;
pub mod dispatch;
pub mod epoch;
pub mod fleet;
mod former_slugs;
pub mod fswrite;
pub mod identity;
pub mod listen;
mod machine;
mod main_claim;
mod mux;
pub mod neighbors;
pub mod note;
mod own_update;
pub mod owner_only;
pub mod password;
pub mod peer;
pub mod pidfile;
mod presence_board;
mod preview;
#[cfg(feature = "scroll-probe")]
mod probe;
mod process_registry;
pub mod protocol;
mod quota;
pub mod registry;
mod rekey;
pub mod release;
mod repo_facts;
pub mod roster;
mod sampler;
pub mod sealed;
pub mod session;
pub mod setup;
pub mod shell_env;
pub mod shutdown_mark;
mod single_flight;
pub mod spend;
pub mod telegram_state;
pub mod textcodec;
pub mod totp;
pub mod tree;
mod update_job;
pub mod update_record;
pub(crate) mod uploads;
pub mod usage;
mod vault;
pub mod watch;
pub mod wording;
pub mod worktree_gc;
mod worktree_notices;

mod routes;
mod serve;

// The daemon socket exists on Unix only: tokio has no Unix socket on Windows
// (#518, amendment M6).
#[cfg(unix)]
pub use serve::socket;

// `ralphy doctor` names an expensive repo by the daemon's own limit (#1267).
pub use process_registry::ProcessSummary;
pub use repo_facts::{EXPENSIVE_READ, SLOW_REFRESH};
pub use wording::DaemonFailure;

#[cfg(test)]
use routes::router_with_roster;
#[cfg(test)]
use routes::{
    confirm_totp_at, content_type, enroll_totp_at, next_poll_delay, now_unix, nudge_await_ready,
    peer_session_open, remint_token_at, require_auth, require_login_at, revoke_totp_at,
    security_state_at, set_password_at, ui_asset, CatchUp, HostedSessionInfo, PeerWatchSet,
    PollCycle, SessionQuery, PEER_POLL_BACKOFF, PEER_POLL_DEADLINE, PEER_POLL_QUIET_PAUSE,
    PEER_POLL_WINDOW_MS,
};
use routes::{router_ticking_every, store_identity, RouterDependencies};
use serve::serve;

/// The daemon's default TCP port. "ralphy" on a phone keypad starts 7-2-5-7.
pub const DEFAULT_PORT: u16 = 7257;

/// The version of this build, as `GET /api/about` gives it.
pub const VERSION: &str = env!("RALPHY_VERSION");

/// The last port a daemon of this host may store; with [`DEFAULT_PORT`] it bounds
/// [`PORT_RANGE`], one port per account of a shared host (ADR-0032 amendment).
pub const LAST_PORT: u16 = 7266;

/// The ports the daemons of one host choose from.
pub const PORT_RANGE: std::ops::RangeInclusive<u16> = DEFAULT_PORT..=LAST_PORT;

/// The embedded workbench UI, baked in at build time like `assets/prompts` — the
/// daemon reads no files from disk at runtime (ADR-0032 §4). Promoted to the
/// daemon's `/` in #200 (PRD #185); the SPA self-gates its login (see
/// [`routes::require_auth`]), so there is no separate server-rendered login page.
pub(crate) static UI: Dir<'_> = include_dir!("$OUT_DIR/ui");

/// The vendored files of [`UI`], each stored as its gzip body (`build/ui_gzip.rs`).
/// Read them through `assets::embedded`, which knows both trees.
pub(crate) static UI_GZ: Dir<'_> = include_dir!("$OUT_DIR/ui-gz");

/// What the composition root decides; everything else is the daemon's.
#[derive(Debug)]
pub struct DaemonConfig {
    /// TCP port for the listener.
    pub port: u16,
    /// The interface to bind. Defaults to `127.0.0.1` (loopback only); a
    /// non-localhost bind is an explicit opt-in that REQUIRES a bearer access
    /// token, enforced at boot by [`auth::AuthPolicy::for_bind`] (ADR-0032 §4).
    pub bind: IpAddr,
    /// Extra host names this daemon answers as, beyond the ones its bind implies:
    /// a `MagicDNS` name, a reverse-proxy hostname. The cross-site gate refuses any
    /// other `Host`, which is what keeps DNS rebinding out — so reaching the
    /// daemon by NAME (rather than by the bound IP) is an explicit declaration.
    pub allowed_hosts: Vec<String>,
    /// Directories this daemon announces itself into as a peer descriptor
    /// (ADR-0052 §3) — typically the OTHER environment's `.ralphy` store, e.g.
    /// `/mnt/c/Users/<user>/.ralphy` from inside WSL. A directory is the only
    /// thing an announcer can know about its peer; empty means "a fleet of one".
    pub peer_stores: Vec<PathBuf>,
    /// The storage provider the vault copies are sent to; `None` sends none (ADR-0103 D2).
    pub cloud_storage: Option<Arc<dyn ralphy_cloud_storage::CloudStorage>>,
    /// The secrets that a settings file unknown to this crate can hold: the first sealing moves
    /// each one to its own file (ADR-0109 D6).
    pub tokens_in_settings: Vec<sealed::TokenInSettings>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            bind: Ipv4Addr::LOCALHOST.into(),
            allowed_hosts: Vec::new(),
            peer_stores: Vec::new(),
            cloud_storage: None,
            tokens_in_settings: Vec::new(),
        }
    }
}

/// Compose the bind address from an interface and port. Centralized so the
/// resolved interface flows through one place (the auth policy keys on
/// `addr.ip()`).
pub fn bind_addr(ip: IpAddr, port: u16) -> SocketAddr {
    SocketAddr::new(ip, port)
}

/// Run the daemon in the foreground until Ctrl+C. Blocking on purpose: the
/// tokio runtime is created and dropped inside, so callers (the sync CLI)
/// never see async types. Its consoles start in no container.
pub fn run(config: DaemonConfig) -> Result<()> {
    run_serving(config, None)
}

/// [`run`], whose consoles start through `console_launcher` (the running
/// `ralphy` binary) in a container each.
// A function beside `run`, not a field of `DaemonConfig`: callers build that
// struct field by field.
pub fn run_hosting_consoles(config: DaemonConfig, console_launcher: PathBuf) -> Result<()> {
    run_serving(config, Some(console_launcher))
}

fn run_serving(config: DaemonConfig, console_launcher: Option<PathBuf>) -> Result<()> {
    // Before the runtime: no thread of the daemon exists yet, so the write to
    // the environment races nothing, and every child started later, by this
    // crate or a library, inherits none of the secrets (ADR-0072 D7).
    let env_token = child_env::take_boot_secrets();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("building the daemon's tokio runtime")?;
    runtime.block_on(serve(config, env_token, console_launcher))
}

/// The per-vendor interactive session-store paths resolved once at daemon boot
/// and handed to the `/api/usage` scan — one `PathBuf` per vendor store. Grouped
/// so onboarding a vendor is a new field, not another positional threaded through
/// every `router` call site (#267); eight adjacent same-typed paths were also
/// transposition-prone (the compiler can't catch two swapped stores). `Default`
/// yields empty paths — a "no store" set the scans tolerate (ADR-0040 C6) — which
/// the daemon's tests use as their all-missing base.
#[derive(Debug, Clone, Default)]
pub struct StorePaths {
    pub claude_projects_dir: PathBuf,
    pub codex_dir: PathBuf,
    pub opencode_db: PathBuf,
    pub kimi_dir: PathBuf,
    pub kimi_code_dir: PathBuf,
    /// The home Ralphy owns for the Kimi consoles.
    pub kimi_owned_home: PathBuf,
    pub copilot_db: PathBuf,
    pub cursor_dir: PathBuf,
    /// The operator's own Grok Build home: the consoles use it, and a run does not.
    pub grok_home: PathBuf,
    /// The root Ralphy owns for `agy`, whose `antigravity-cli/` folder holds its store.
    pub antigravity_root: PathBuf,
    /// The Telegram config the daemon sends its console messages with
    /// (ADR-0085 D14). Empty: no config, and no message is sent, so a test's
    /// daemon never reaches Telegram.
    pub telegram_config: PathBuf,
}

/// The daemon's HTTP surface. Real routes sit *before* the embedded-UI
/// fallback. `GET /api/identity` returns the loaded identity as JSON, or 404
/// when the daemon is un-baptized, so the static page can render "avatar name"
/// at runtime (the embedded HTML bakes in no identity).
#[expect(
    clippy::too_many_arguments,
    reason = "the identity, the paths, the start time, the shutdown signal and the auth state"
)]
pub fn router(
    identity: Option<identity::Identity>,
    registry_path: PathBuf,
    usage_dir: PathBuf,
    stores: StorePaths,
    start: Instant,
    shutdown: tokio::sync::watch::Receiver<bool>,
    auth: Arc<auth::AuthState>,
) -> Router {
    router_tracking(
        store_identity(identity, &registry_path),
        registry_path,
        usage_dir,
        stores,
        start,
        shutdown,
        auth,
        mux::Sockets::default(),
    )
}

/// [`router`], whose attention tick reads the runs every `every`: a test
/// passes a short period, the daemon ticks every 3 seconds. The arguments of
/// [`router`] come in pairs, `(usage_dir, stores)`, `(start, shutdown)` and
/// `(auth, every)`.
pub fn router_with_attention_every(
    identity: Option<identity::Identity>,
    registry_path: PathBuf,
    (usage_dir, stores): (PathBuf, StorePaths),
    (start, shutdown): (Instant, tokio::sync::watch::Receiver<bool>),
    (auth, every): (Arc<auth::AuthState>, std::time::Duration),
) -> Router {
    let dependencies = RouterDependencies::of(auth);
    router_ticking_every(
        store_identity(identity, &registry_path),
        registry_path,
        (usage_dir, stores),
        (start, every),
        (shutdown, dependencies),
    )
}

/// [`router`], whose neighbor search asks `neighbor_ports` instead of the
/// port range: a test passes the ports of its own listeners.
pub fn router_with_neighbor_ports(
    identity: Option<identity::Identity>,
    registry_path: PathBuf,
    (usage_dir, stores): (PathBuf, StorePaths),
    (start, shutdown): (Instant, tokio::sync::watch::Receiver<bool>),
    (auth, neighbor_ports): (Arc<auth::AuthState>, Vec<u16>),
) -> Router {
    let dependencies = RouterDependencies {
        neighbor_ports: Some(neighbor_ports),
        ..RouterDependencies::of(auth)
    };
    router_ticking_every(
        store_identity(identity, &registry_path),
        registry_path,
        (usage_dir, stores),
        (start, attention::tick::EVERY),
        (shutdown, dependencies),
    )
}

/// [`router`], whose containers view looks for engines with `engines`: a test
/// passes a search that names only its own fakes.
pub fn router_with_engines(
    identity: Option<identity::Identity>,
    registry_path: PathBuf,
    (usage_dir, stores): (PathBuf, StorePaths),
    (start, shutdown): (Instant, tokio::sync::watch::Receiver<bool>),
    (auth, engines): (Arc<auth::AuthState>, ralphy_containers::EngineSearch),
) -> Router {
    let dependencies = RouterDependencies {
        engines,
        ..RouterDependencies::of(auth)
    };
    router_ticking_every(
        store_identity(identity, &registry_path),
        registry_path,
        (usage_dir, stores),
        (start, attention::tick::EVERY),
        (shutdown, dependencies),
    )
}

/// [`router`], with the live identity `identity` and the page sockets
/// `page_sockets` tracks.
#[expect(
    clippy::too_many_arguments,
    reason = "the arguments of the public `router`, and the page sockets of `serve`"
)]
pub(crate) fn router_tracking(
    identity: identity::LiveIdentity,
    registry_path: PathBuf,
    usage_dir: PathBuf,
    stores: StorePaths,
    start: Instant,
    shutdown: tokio::sync::watch::Receiver<bool>,
    auth: Arc<auth::AuthState>,
    page_sockets: mux::Sockets,
) -> Router {
    router_ticking_every(
        identity,
        registry_path,
        (usage_dir, stores),
        (start, attention::tick::EVERY),
        (
            shutdown,
            RouterDependencies {
                page_sockets,
                ..RouterDependencies::of(auth)
            },
        ),
    )
}

#[cfg(test)]
mod tests;
