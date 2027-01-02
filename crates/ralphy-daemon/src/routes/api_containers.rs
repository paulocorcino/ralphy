//! `GET /api/containers`: the container engines of this machine and of its peers,
//! with their containers, or the reason they cannot be read (ADR-0105 D9). The
//! header `x-ralphy-unanswered` names the peers that did not answer. `?local=1`
//! asks for this daemon only. `fresh=1` asks for a new search, and `only=state` for
//! the switch of this daemon alone, with no engine.
//!
//! `kind=images|volumes|networks` asks for those in place of the containers, and
//! `kind=counts` for how many of each there are.
//!
//! `GET /api/containers/detail?daemon=&engine=&id=`: one container of this daemon,
//! or of the peer that `daemon` names; with `kind`, one object of that kind.
//! `GET /api/containers/origin`, with the same query, answers where a container
//! comes from and what it reaches.
//! `GET /api/containers/removal?daemon=&engine=&target=container|containers|project|image&id=`
//! answers what a removal of that target can take. Several IDs have a `,` between them.

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use ralphy_containers::ObjectKind;

use super::{Caller, RouterShared};
use crate::containers::{
    Containers, EngineKey, ListKind, ObjectId, OneRead, Search, TargetKind, View,
};
use crate::peer::client::RELAYED_DEVICE;
use crate::peer::join::name_unanswered;
use crate::wording::{failure_reply, DaemonFailure};

mod hosts;
mod on_peer;
mod removal;

use hosts::{under_owners, Host, HostState};
use on_peer::Peers;

#[derive(Debug, Default, serde::Deserialize)]
struct ContainersQuery {
    local: Option<u32>,
    fresh: Option<u32>,
    only: Option<Only>,
    /// What to list in place of the containers.
    kind: Option<ListKind>,
}

/// The one part of the reply that a caller can ask alone.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Only {
    State,
}

/// The reply of the route. It is a list, so that a daemon that did not answer
/// can have a row of its own.
#[derive(Debug, serde::Serialize)]
struct ContainersReply<Row> {
    daemons: Vec<Row>,
}

#[derive(Debug, serde::Serialize)]
struct DaemonContainers {
    /// The daemon's id; `None` for one with no identity.
    daemon: Option<String>,
    #[serde(flatten)]
    view: View,
}

#[derive(Debug, Default, serde::Deserialize)]
struct DetailQuery {
    daemon: Option<String>,
    #[serde(default)]
    engine: String,
    #[serde(default)]
    id: String,
    /// What `id` is of, for a detail; `None` is a container.
    kind: Option<ObjectKind>,
    /// What `id` is of, for a removal.
    target: Option<TargetKind>,
}

/// What is read of one container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Detail,
    Origin,
}

impl Part {
    fn path(self) -> &'static str {
        match self {
            Self::Detail => "/api/containers/detail",
            Self::Origin => "/api/containers/origin",
        }
    }
}

/// The reply of a route of one container, with what was asked: a late reply is told from
/// that of the container the page shows now.
#[derive(Debug, serde::Serialize)]
struct OneReply<T> {
    daemon: Option<String>,
    engine: String,
    id: String,
    #[serde(flatten)]
    read: OneRead<T>,
}

/// Whether the caller may read what it asks. A machine client, which is a peer
/// daemon, reads only the list of this daemon (ADR-0105 D9, D12).
// The daemon has no console token yet: ADR-0076 brings it, and its refusal here.
fn may_read(query: &ContainersQuery, headers: &HeaderMap) -> bool {
    query.local == Some(1) || is_operator(headers)
}

fn is_operator(headers: &HeaderMap) -> bool {
    !headers.contains_key(header::AUTHORIZATION)
}

/// Whether the caller gets the text of an engine (ADR-0105 D17): a page of this
/// daemon, or a main daemon that asks for one of its own pages.
fn gets_engine_text(headers: &HeaderMap) -> bool {
    is_operator(headers) || headers.contains_key(RELAYED_DEVICE)
}

/// Who asked, for the peers. The page of a daemon with no login can have no device.
fn device_of(caller: Option<Extension<Caller>>) -> String {
    let device = caller.and_then(|Extension(caller)| caller.device);
    device.map_or_else(|| "unknown".to_owned(), |device| device.to_string())
}

async fn view(containers: &Containers, query: &ContainersQuery) -> anyhow::Result<View> {
    let search = if query.fresh == Some(1) {
        Search::New
    } else {
        Search::Kept
    };
    match query.only {
        Some(Only::State) => Ok(containers.switch()),
        None => match query.kind {
            Some(what) => containers.read_listed(search, what).await,
            None => containers.read(search).await,
        },
    }
}

/// The row of this daemon.
async fn own_row(
    State(ContainersState {
        containers, peers, ..
    }): &Shared,
    query: &ContainersQuery,
    headers: &HeaderMap,
) -> anyhow::Result<DaemonContainers> {
    let view = view(containers, query).await?;
    let view = if gets_engine_text(headers) {
        view
    } else {
        view.without_engine_text()
    };
    let daemon = peers.daemon_id.clone();
    Ok(DaemonContainers { daemon, view })
}

/// The rows of this daemon and of every peer, read at the same time.
async fn joined(
    shared: &Shared,
    query: &ContainersQuery,
    headers: &HeaderMap,
    device: &str,
) -> Response {
    let peers = &shared.peers;
    let (own, others) = tokio::join!(
        own_row(shared, query, headers),
        peers.hosts((query.fresh == Some(1), query.kind), device)
    );
    let own = own.and_then(|row| Ok(serde_json::from_value(serde_json::to_value(row)?)?));
    // The rows of the peers are there also when this daemon could not read its own.
    let own = own.unwrap_or_else(|error| {
        log_not_read(&error);
        Host::without_engines(peers.daemon_id.clone(), HostState::NoAnswer)
    });
    let reads = others.iter();
    let reads = reads.filter_map(|one| Some((one.daemon.clone()?, one.state.gave_list())));
    shared.containers.peers_were_read(reads);
    let silent = others.iter().filter(|one| one.state == HostState::NoAnswer);
    let silent: Vec<String> = silent.filter_map(|one| one.daemon.clone()).collect();
    let mut daemons = vec![own];
    daemons.extend(others);
    under_owners(&mut daemons);
    let mut response = Json(ContainersReply { daemons }).into_response();
    name_unanswered(&mut response, &silent);
    response
}

fn log_not_read(error: &anyhow::Error) {
    let error = format!("{error:#}");
    tracing::warn!(error, "the containers could not be read");
}

fn not_read(error: &anyhow::Error) -> Response {
    log_not_read(error);
    let message = "the containers of this machine could not be read";
    (StatusCode::INTERNAL_SERVER_ERROR, message).into_response()
}

fn bad_target(status: StatusCode) -> Response {
    let failure = DaemonFailure::ContainersBadTarget.failure(&[]);
    (status, Json(failure_reply(&failure))).into_response()
}

/// One container of this daemon.
async fn own_part(
    part: Part,
    State(ContainersState {
        containers,
        peers,
        registry,
    }): &Shared,
    query: DetailQuery,
    (engine, id): (EngineKey, ObjectId),
    headers: &HeaderMap,
) -> Response {
    let what = query.kind;
    let asked = (peers.daemon_id.clone(), query);
    match part {
        Part::Detail => match what {
            Some(what) => {
                let detail = containers
                    .object_detail(&engine, (what, &id), registry)
                    .await;
                one_reply(detail, asked, headers)
            }
            None => one_reply(containers.detail(&engine, &id).await, asked, headers),
        },
        Part::Origin => {
            let origin = containers.origin(&engine, &id, registry).await;
            one_reply(origin, asked, headers)
        }
    }
}

fn one_reply<T: serde::Serialize>(
    read: anyhow::Result<OneRead<T>>,
    (daemon, query): (Option<String>, DetailQuery),
    headers: &HeaderMap,
) -> Response {
    match read {
        Ok(read) => Json(OneReply {
            daemon,
            engine: query.engine,
            id: query.id,
            read: if gets_engine_text(headers) {
                read
            } else {
                read.without_engine_text()
            },
        })
        .into_response(),
        Err(e) => not_read(&e),
    }
}

#[derive(Clone)]
struct ContainersState {
    containers: Arc<Containers>,
    peers: Peers,
    /// The projects of this daemon, whose files an origin can name.
    registry: PathBuf,
}

type Shared = State<ContainersState>;

pub(crate) fn containers_routes(s: &RouterShared) -> Router {
    let state = ContainersState {
        containers: Arc::clone(&s.containers),
        peers: Peers {
            store: s.peers_dir.clone(),
            bound_port: s.bound_port,
            daemon_id: s.daemon_id.clone(),
        },
        registry: s.registry_path.clone(),
    };
    let one = |part| get(move |a, b, c, d| get_part(part, a, b, c, d));
    Router::new()
        .route("/api/containers", get(get_list))
        .route("/api/containers/detail", one(Part::Detail))
        .route("/api/containers/origin", one(Part::Origin))
        .route("/api/containers/removal", get(removal::get_plan))
        .with_state(state)
}

async fn get_list(
    shared: Shared,
    Query(query): Query<ContainersQuery>,
    caller: Option<Extension<Caller>>,
    headers: HeaderMap,
) -> Response {
    if !may_read(&query, &headers) {
        let message = "a machine client reads only the containers of this daemon";
        return (StatusCode::FORBIDDEN, message).into_response();
    }
    if query.local == Some(1) || query.only.is_some() {
        let daemons = own_row(&shared, &query, &headers)
            .await
            .map(|row| vec![row]);
        return match daemons {
            Ok(daemons) => Json(ContainersReply { daemons }).into_response(),
            Err(e) => not_read(&e),
        };
    }
    joined(&shared, &query, &headers, &device_of(caller)).await
}

/// The shapes are checked before anything reads an engine or asks a peer (ADR-0105
/// D10). A machine client reads only this daemon, so a peer never asks another one.
async fn get_part(
    part: Part,
    shared: Shared,
    Query(query): Query<DetailQuery>,
    caller: Option<Extension<Caller>>,
    headers: HeaderMap,
) -> Response {
    let id = match (part, query.kind) {
        (Part::Detail, Some(what)) => ObjectId::of_kind(what, &query.id),
        (Part::Detail, None) | (Part::Origin, _) => ObjectId::parse(&query.id),
    };
    let ids = (EngineKey::parse(&query.engine), id);
    let is_own = query.daemon.is_none() || query.daemon == shared.peers.daemon_id;
    if !is_own && !is_operator(&headers) {
        return bad_target(StatusCode::NOT_FOUND);
    }
    let (Some(engine), Some(id)) = ids else {
        return bad_target(StatusCode::BAD_REQUEST);
    };
    if is_own {
        return own_part(part, &shared, query, (engine, id), &headers).await;
    }
    let answer = shared
        .peers
        .part(part.path(), &query, &device_of(caller))
        .await;
    answer.unwrap_or_else(|| bad_target(StatusCode::NOT_FOUND))
}
