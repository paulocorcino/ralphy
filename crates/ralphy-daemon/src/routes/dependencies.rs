//! What the composition root gives a router, and the constructors that take it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;

#[cfg(test)]
use super::store_identity;
use super::{build_router, Push};
use crate::StorePaths;
use crate::{auth, identity, session};

pub(crate) type AgentLocator = Arc<dyn Fn(session::Agent) -> Option<PathBuf> + Send + Sync>;

pub(crate) struct RouterDependencies {
    pub(crate) auth: Arc<auth::AuthState>,
    pub(crate) roster_locator: AgentLocator,
    /// Tracks the page sockets, so the stop of `serve` can wait for them.
    pub(crate) page_sockets: crate::mux::Sockets,
    /// The ports the neighbor search asks; `None` is the range without this
    /// daemon's own port. A test passes the ports of its own listeners.
    pub(crate) neighbor_ports: Option<Vec<u16>>,
    /// The daemon reads the plan quota on a tick; a router a test builds does not.
    pub(crate) quota_tick: bool,
    /// The storage provider of the vault copies, which the composition root chose.
    pub(crate) cloud_storage: Option<Arc<dyn ralphy_cloud_storage::CloudStorage>>,
    /// Where this daemon looks for container engines; only `serve` looks on
    /// this machine.
    pub(crate) engines: ralphy_containers::EngineSearch,
    /// Tracks the operations on containers, so the stop of `serve` can wait for them.
    pub(crate) operations: crate::mux::Sockets,
}

impl RouterDependencies {
    /// What a router gets besides `auth` when nobody chose more: it asks for
    /// no quota, sends no copy and knows no container engine.
    pub(crate) fn of(auth: Arc<auth::AuthState>) -> Self {
        Self {
            auth,
            roster_locator: Arc::new(session::Agent::locate_program),
            page_sockets: crate::mux::Sockets::default(),
            neighbor_ports: None,
            quota_tick: false,
            cloud_storage: None,
            engines: ralphy_containers::EngineSearch::default(),
            operations: crate::mux::Sockets::default(),
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    reason = "the router's stores, clock, shutdown and dependencies; \
         its callers are the daemon tests"
)]
pub(crate) fn router_with_roster(
    identity: Option<identity::Identity>,
    registry_path: PathBuf,
    usage_dir: PathBuf,
    stores: StorePaths,
    start: Instant,
    shutdown: tokio::sync::watch::Receiver<bool>,
    dependencies: RouterDependencies,
) -> Router {
    router_ticking_every(
        store_identity(identity, &registry_path),
        registry_path,
        (usage_dir, stores),
        (start, crate::attention::tick::EVERY),
        (shutdown, dependencies),
    )
}

/// [`router_with_roster`], whose attention tick runs every `attention_every`.
pub(crate) fn router_ticking_every(
    identity: identity::LiveIdentity,
    registry_path: PathBuf,
    stores: (PathBuf, StorePaths),
    timing: (Instant, Duration),
    wiring: (tokio::sync::watch::Receiver<bool>, RouterDependencies),
) -> Router {
    router_with_pushes(identity, registry_path, stores, timing, wiring).0
}

/// [`router_ticking_every`] and the push bus its `/ws` relays, so a test can
/// listen to it.
pub(crate) fn router_with_pushes(
    identity: identity::LiveIdentity,
    registry_path: PathBuf,
    stores: (PathBuf, StorePaths),
    timing: (Instant, Duration),
    wiring: (tokio::sync::watch::Receiver<bool>, RouterDependencies),
) -> (Router, tokio::sync::broadcast::Sender<Push>) {
    let (shutdown, dependencies) = wiring;
    let wiring = (shutdown, dependencies, None);
    let (router, pushes, _) = build_router(identity, registry_path, stores, timing, wiring);
    (router, pushes)
}

/// [`router_ticking_every`] whose consoles start through the launcher, the
/// last of `wiring`, in a container each; `None` starts them in none.
pub(crate) fn router_hosting_consoles(
    identity: identity::LiveIdentity,
    registry_path: PathBuf,
    stores: (PathBuf, StorePaths),
    timing: (Instant, Duration),
    wiring: Wiring,
) -> Router {
    build_router(identity, registry_path, stores, timing, wiring).0
}

/// The shutdown signal, the dependencies, and the console launcher of a router.
pub(crate) type Wiring = (
    tokio::sync::watch::Receiver<bool>,
    RouterDependencies,
    Option<PathBuf>,
);

/// [`router_ticking_every`] and the cloud claim on it, so a test can age the claim.
#[cfg(test)]
pub(crate) fn router_with_cloud_claim(
    identity: identity::LiveIdentity,
    registry_path: PathBuf,
    stores: (PathBuf, StorePaths),
    timing: (Instant, Duration),
    wiring: (tokio::sync::watch::Receiver<bool>, RouterDependencies),
) -> (Router, crate::main_claim::SharedClaim) {
    let (shutdown, dependencies) = wiring;
    let wiring = (shutdown, dependencies, None);
    let (router, _, claim) = build_router(identity, registry_path, stores, timing, wiring);
    (router, claim)
}
