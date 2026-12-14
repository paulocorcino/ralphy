//! `/api/fleet*`: the federated repo list, and the nudge that starts a peer
//! (ADR-0052).

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Json;
use axum::Router;

use super::RouterShared;
use crate::peer::join::{PeerAnswer, PeerJoin};
use crate::peer::read_peer_store;
use crate::repo_facts::{self, RepoFactsFlight};
use crate::{fleet, identity, peer, registry};

/// The path of a peer's own repo list.
const PEER_REPOS: &str = "/api/repos";

mod nudge;
pub(crate) use nudge::*;

#[cfg(test)]
mod tests;

/// What each peer last showed this daemon, keyed by `daemon_id`. Held for the
/// router's lifetime — same ownership model as `sessions`/`watchers`, so the
/// public `router` signature holds.
pub(crate) type PeerRepoCache =
    Arc<std::sync::Mutex<std::collections::HashMap<String, PeerMemory>>>;

/// The last repo list a peer served and the last environment label its
/// handshake gave. Each is kept until a newer answer replaces it.
#[derive(Default)]
pub(crate) struct PeerMemory {
    pub(crate) repos: Option<fleet::PeerRepoStore>,
    pub(crate) environment: Option<String>,
}

/// What one probe found: the peer's state, the label its handshake gave, and
/// the repos it served.
type Probed = (
    peer::client::PeerStatus,
    Option<String>,
    Option<fleet::PeerRepoStore>,
);

/// One peer as the workbench sees it: who it is, where it runs, and what this
/// daemon just observed about it. `state` is the grouping key; `diagnosis` is
/// the sentence shown when that state is not `reachable`.
#[derive(serde::Serialize)]
pub(crate) struct PeerView {
    pub(crate) daemon_id: String,
    pub(crate) name: String,
    pub(crate) avatar: String,
    pub(crate) environment: String,
    /// The peer's OS family, for the icon; empty when its descriptor predates it.
    pub(crate) os: String,
    pub(crate) state: String,
    pub(crate) diagnosis: String,
    /// Whether this peer advertised how to wake it (a WSL unit).
    pub(crate) nudgeable: bool,
    /// Whether this daemon reaches the peer through an `ssh` tunnel it holds.
    pub(crate) tunnel: bool,
    /// The SSH destination and key file of that tunnel, so the Hosts dialog
    /// can fill its form to edit the host (ADR-0067, amendment "the Hosts
    /// dialog", H3). What the descriptor holds; never a secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) destination: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) identity_file: Option<String>,
}

/// `GET /api/fleet`: the federated repo view (ADR-0052 §5) — every peer this
/// daemon can see plus every repo the fleet knows, as
/// `{ peers: [...], repos: [...] }`.
///
/// Reads the peer store FRESH and probes every peer on EVERY request, holding no
/// background state: same contract as `/api/repos`. A cached liveness table would
/// contradict "a descriptor is a claim, not a fact" — the answer is what is true
/// now, not what was true when a poller last ran.
///
/// `/api/repos` is deliberately untouched: this route is additive, so nothing
/// pinned to the local list changes shape.
pub(crate) async fn fleet_route(
    local: LocalRepos,
    join: Arc<PeerJoin>,
    this: ThisDaemon,
    repo_cache: PeerRepoCache,
    bound_port: u16,
) -> Response {
    let ThisDaemon {
        identity,
        environment,
    } = this;
    let (mut descriptors, rejects) = read_peer_store(join.peers_dir().to_path_buf()).await;
    let probe_id = identity
        .as_ref()
        .map_or_default(|identity| identity.id.to_string());

    // The local rows wait for a git read in flight while the peers answer.
    let (probed, mut repos) = tokio::join!(
        probe_all(&descriptors, &probe_id, bound_port, &join),
        local_rows(&local, identity.as_ref(), &environment),
    );
    let recalled = recall_repos(&repo_cache, &mut descriptors, &probed);

    let fallback = probe_did_not_complete();
    let (mut peer_views, aggregate_input) = peer_rows(&descriptors, &probed, &recalled, &fallback);
    // A rejected record is DEGRADED, never dropped: the operator has a file on
    // disk that is not doing what they think it is, and only this list says so.
    peer_views.extend(rejects.iter().map(reject_view));

    repos.extend(fleet::aggregate(
        ("", "", &environment, &registry::RegistryStore::default()),
        &aggregate_input,
    ));
    // The order `fleet::aggregate` sorts by.
    repos.sort_by(|a, b| {
        (&a.environment, &a.daemon_id, &a.id).cmp(&(&b.environment, &b.daemon_id, &b.id))
    });
    // `this` names this daemon even when it serves no local repo, so the
    // sidebar can head its own group.
    let this = serde_json::json!({
        "daemon_id": probe_id,
        "daemon_name": identity.as_ref().map_or_default(|i| i.name.as_str()),
        "environment": environment,
        "os": fleet::THIS_OS,
    });
    Json(serde_json::json!({ "peers": peer_views, "repos": repos, "this": this })).into_response()
}

/// Probe every peer's handshake, each in its own task, while the join asks
/// every peer for its repos; the slot of a peer whose task failed stays `None`.
async fn probe_all(
    descriptors: &[peer::PeerDescriptor],
    probe_id: &str,
    bound_port: u16,
    join: &PeerJoin,
) -> Vec<Option<Probed>> {
    // Probe every peer CONCURRENTLY: with a 2 s per-peer timeout, dialling them
    // one after another would make the page cost the sum of the down ones.
    let mut set = tokio::task::JoinSet::new();
    for (index, d) in descriptors.iter().cloned().enumerate() {
        let probe_id = probe_id.to_owned();
        set.spawn(async move { (index, handshake(d, probe_id, bound_port).await) });
    }
    let (handshakes, answers) =
        tokio::join!(collect_probes(set, descriptors.len()), join.ask(PEER_REPOS));
    handshakes
        .into_iter()
        .zip(descriptors)
        .map(|(slot, d)| {
            let (status, environment, _) = slot?;
            let answer = answers
                .iter()
                .find(|(asked, _)| asked.daemon_id == d.daemon_id);
            Some(settle(
                status,
                environment,
                answer.map(|(_, answer)| answer.as_ref()),
                d,
            ))
        })
        .collect()
}

/// The handshake of one peer. It owns its inputs because it runs as its own
/// task.
async fn handshake(d: peer::PeerDescriptor, probe_id: String, bound_port: u16) -> Probed {
    let (status, environment) = peer::client::probe_hello(
        &d,
        peer::client::SelfRef {
            port: bound_port,
            daemon_id: &probe_id,
        },
    )
    .await;
    (status, environment, None)
}

/// One peer's state and repos from its handshake and its answer to
/// `/api/repos`. Only a reachable peer contributes repos; an unreachable one
/// is still listed (marked, never removed). A peer that shook hands but then
/// gave no answer is unreachable, and keeps its last-known repos.
fn settle(
    status: peer::client::PeerStatus,
    environment: Option<String>,
    answer: Option<&PeerAnswer>,
    d: &peer::PeerDescriptor,
) -> Probed {
    if !matches!(status, peer::client::PeerStatus::Reachable) {
        return (status, environment, None);
    }
    match answer {
        Some(PeerAnswer::Unanswered { reason }) => {
            tracing::warn!(
                peer = %d.environment,
                %reason,
                "could not read a peer's repos; keeping its last-known ones"
            );
            let why = reason.clone();
            (
                peer::client::PeerStatus::Unreachable { why },
                environment,
                None,
            )
        }
        Some(PeerAnswer::Answered { status: code, body }) => {
            let store = repos_of(d, *code, body);
            (status, environment, store)
        }
        None => (status, environment, None),
    }
}

/// The repos a reachable peer served on `/api/repos`, or `None` when it
/// refused or served a body this daemon cannot read.
fn repos_of(d: &peer::PeerDescriptor, code: u16, body: &[u8]) -> Option<fleet::PeerRepoStore> {
    if code != 200 {
        tracing::warn!(
            peer = %d.environment,
            %code,
            "peer answered the handshake but refused /api/repos; \
            keeping its last-known repos"
        );
        return None;
    }
    let store = fleet::store_from_repos_json(body);
    if store.is_none() {
        tracing::warn!(
            peer = %d.environment,
            "peer served an /api/repos body this daemon cannot read; \
            keeping its last-known repos"
        );
    }
    store
}

/// Wait for every probe task and put each result in its peer's slot.
async fn collect_probes(
    mut set: tokio::task::JoinSet<(usize, Probed)>,
    len: usize,
) -> Vec<Option<Probed>> {
    let mut probed: Vec<Option<Probed>> = (0..len).map(|_| None).collect();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((index, found)) => {
                *probed
                    .get_mut(index)
                    .expect("each probe index is below the peer count") = Some(found);
            }
            Err(e) => tracing::warn!(error = %e, "a peer probe task failed"),
        }
    }
    probed
}

/// Remember what each peer just served, and recall it for the ones that could
/// not be asked. Sync on purpose: the guard is a `std::sync::Mutex`.
fn recall_repos(
    repo_cache: &PeerRepoCache,
    descriptors: &mut [peer::PeerDescriptor],
    probed: &[Option<Probed>],
) -> Vec<Option<fleet::PeerRepoStore>> {
    // INVARIANT: the guard is taken and dropped inside this function — it is a
    // `std::sync::Mutex` and there is no `.await` here.
    //
    // The descriptor's label is what the peer said when it was paired; its
    // handshake is what it says now, and the last handshake is what it said
    // before it stopped answering (ADR-0067, amendment "the header in
    // capitals, the label from the handshake"). The file on disk is left as
    // `host add` wrote it.
    let mut cache = match repo_cache.lock() {
        Ok(cache) => cache,
        Err(poisoned) => poisoned.into_inner(),
    };
    descriptors
        .iter_mut()
        .zip(probed.iter())
        .map(|(d, slot)| {
            let memory = cache.entry(d.daemon_id.clone()).or_default();
            memory.remember(slot.as_ref());
            if let Some(environment) = &memory.environment {
                d.environment.clone_from(environment);
            }
            memory.repos.clone()
        })
        .collect()
}

impl PeerMemory {
    /// Keep the label and the repos a probe just found; what it did not find
    /// keeps its last value.
    fn remember(&mut self, probed: Option<&Probed>) {
        if let Some((_, live, fresh)) = probed {
            if live.is_some() {
                self.environment.clone_from(live);
            }
            if fresh.is_some() {
                self.repos.clone_from(fresh);
            }
        }
    }
}

/// The state of a peer whose probe task itself failed.
fn probe_did_not_complete() -> peer::client::PeerStatus {
    peer::client::PeerStatus::Unreachable {
        why: "the probe did not complete".to_owned(),
    }
}

/// One peer as `fleet::aggregate` reads it.
type AggregateInput<'a> = (
    &'a peer::PeerDescriptor,
    &'a peer::client::PeerStatus,
    Option<&'a fleet::PeerRepoStore>,
);

/// The row of every peer, and what `fleet::aggregate` needs of it.
fn peer_rows<'a>(
    descriptors: &'a [peer::PeerDescriptor],
    probed: &'a [Option<Probed>],
    recalled: &'a [Option<fleet::PeerRepoStore>],
    fallback: &'a peer::client::PeerStatus,
) -> (Vec<PeerView>, Vec<AggregateInput<'a>>) {
    let mut peer_views: Vec<PeerView> = Vec::with_capacity(descriptors.len());
    let mut aggregate_input: Vec<AggregateInput<'a>> = Vec::with_capacity(descriptors.len());
    // A probe whose task itself failed is reported as unreachable rather than
    // dropped — the operator must see the peer, not a silently shorter list.
    for ((d, slot), store) in descriptors.iter().zip(probed.iter()).zip(recalled.iter()) {
        let status = match slot {
            Some((status, _, _)) => status,
            None => fallback,
        };
        peer_views.push(peer_view(d, status));
        aggregate_input.push((d, status, store.as_ref()));
    }
    (peer_views, aggregate_input)
}

/// The row of one peer, from its descriptor and the state just observed.
fn peer_view(d: &peer::PeerDescriptor, status: &peer::client::PeerStatus) -> PeerView {
    PeerView {
        daemon_id: d.daemon_id.clone(),
        name: d.name.clone(),
        avatar: d.avatar.clone(),
        environment: d.environment.clone(),
        os: d.os.clone(),
        state: status.state().to_owned(),
        diagnosis: status.diagnosis(&d.environment),
        nudgeable: d.nudge.is_some(),
        tunnel: d.tunnel.is_some(),
        destination: d.tunnel.as_ref().map(|t| t.destination.clone()),
        identity_file: d.tunnel.as_ref().and_then(|t| t.identity_file.clone()),
    }
}

/// The row of a peer record this daemon could not read. A record on an
/// older peer protocol keeps its identity, so its group shows its name.
fn reject_view(reject: &peer::PeerReject) -> PeerView {
    if let peer::PeerReject::IncompatibleVersion {
        daemon_id,
        environment,
        ..
    } = reject
    {
        return PeerView {
            daemon_id: daemon_id.clone(),
            environment: environment.clone(),
            state: "version-mismatch".to_owned(),
            ..unreadable_view(reject)
        };
    }
    unreadable_view(reject)
}

/// The row of a peer record with no identity this daemon can trust.
fn unreadable_view(reject: &peer::PeerReject) -> PeerView {
    PeerView {
        // A synthetic id keyed on the FILE: the browser groups by
        // `daemon_id`, so a shared empty string would collapse two bad
        // descriptors into one row and lose the first one's diagnosis.
        daemon_id: format!("malformed:{}", reject.file()),
        name: reject.file().to_owned(),
        avatar: "❔".to_owned(),
        environment: "unknown".to_owned(),
        os: String::new(),
        state: "malformed".to_owned(),
        diagnosis: reject.why(),
        nudgeable: false,
        tunnel: false,
        destination: None,
        identity_file: None,
    }
}

/// The rows of this daemon's own repos; none when they cannot be built.
async fn local_rows(
    local: &LocalRepos,
    identity: Option<&identity::Identity>,
    environment: &str,
) -> Vec<fleet::FederatedRepo> {
    let local_store = match registry::load_from(&local.registry_path) {
        Ok(store) => store,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "failed to load repo registry; federating an empty local list"
            );
            registry::RegistryStore::default()
        }
    };
    let local_id = identity.map_or_default(|i| i.id.to_string());
    let local_name = identity.map_or_default(|i| i.name.clone());
    // No git here: a row takes the branch of a read kept or in flight, and has
    // none before the first `/api/repos`. Its `reachable` stats the disk, so the
    // rows are built on the blocking pool.
    let branches = repo_facts::known_branches(&local.facts, &local_store).await;
    let environment = environment.to_owned();
    let local_rows = tokio::task::spawn_blocking(move || {
        fleet::local_rows(
            (&local_id, &local_name, &environment, &local_store),
            &branches,
        )
    })
    .await;
    match local_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!(error = %e, "the local repo rows did not complete; federating none");
            Vec::new()
        }
    }
}

/// This daemon's own repos: the registry, and the git reads `/api/repos` shares.
#[derive(Clone)]
pub(crate) struct LocalRepos {
    pub(crate) registry_path: PathBuf,
    pub(crate) facts: Arc<RepoFactsFlight>,
}

/// Who this daemon is: its identity, when it has one, and its environment.
#[derive(Clone)]
pub(crate) struct ThisDaemon {
    pub(crate) identity: Option<identity::Identity>,
    pub(crate) environment: String,
}

/// `/api/fleet*`: the federated repo list and the nudge.
pub(crate) fn fleet_routes(s: &RouterShared) -> Router {
    let bound_port = s.bound_port;
    Router::new()
        .route(
            "/api/fleet",
            get({
                let local = LocalRepos {
                    registry_path: s.registry_path.clone(),
                    facts: Arc::clone(&s.repo_facts),
                };
                let join = Arc::clone(&s.peer_join);
                let identity = s.identity.clone();
                let environment = s.environment.clone();
                let cache = Arc::clone(&s.peer_repo_cache);
                move || {
                    let this = ThisDaemon {
                        identity: identity.current(),
                        environment: environment.clone(),
                    };
                    fleet_route(
                        local.clone(),
                        Arc::clone(&join),
                        this,
                        Arc::clone(&cache),
                        bound_port,
                    )
                }
            }),
        )
        .route(
            "/api/fleet/nudge",
            post({
                let peers = s.peers_dir.clone();
                // The nudge waits for the peer to answer, so it probes — and a
                // probe needs to know who this daemon is to refuse dialling itself.
                let daemon_id = s.daemon_id.clone();
                move |q: Query<NudgeQuery>| {
                    fleet_nudge_route(peers.clone(), daemon_id.clone(), bound_port, q.0.daemon_id)
                }
            }),
        )
}
