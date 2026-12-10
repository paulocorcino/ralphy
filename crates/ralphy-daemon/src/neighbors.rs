//! The neighbors of a shared host: the daemons of the other accounts on this
//! host, each on its own port of the range (ADR-0032 amendment of 2026-11-30, S7).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::body::Bytes;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio::time::Instant;

/// The store marker whose presence keeps this daemon out of every neighbor list.
pub const HIDE_MARKER: &str = "daemon-hide-from-neighbors";

/// How long the search waits for one port.
const ASK_TIMEOUT: Duration = Duration::from_millis(300);

/// How long a found list is served again before the ports are asked again.
const KEEP_FOR: Duration = Duration::from_secs(30);

/// The largest neighbor reply read; the three fields fit well inside it.
const MAX_REPLY: usize = 4096;

/// The longest name or avatar a neighbor reply may carry.
const MAX_FIELD_CHARS: usize = 64;

/// What a neighbor tells about itself: these three fields and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Neighbor {
    pub name: String,
    pub avatar: String,
    pub port: u16,
}

/// Asks the other ports of the range for their neighbor, and keeps the list.
#[derive(Debug)]
pub struct NeighborSearch {
    ports: Vec<u16>,
    kept: Mutex<Option<(Instant, Vec<Neighbor>)>>,
}

impl NeighborSearch {
    /// A search over `ports`: the range without this daemon's own port.
    pub fn new(ports: Vec<u16>) -> Self {
        Self {
            ports,
            kept: Mutex::new(None),
        }
    }

    /// The neighbors that answer, in port order. A list found less than 30 s
    /// ago is served again without asking. The lock is held across the search,
    /// so callers that come at once wait for one search and share its list.
    pub async fn list(&self) -> Vec<Neighbor> {
        let mut kept = self.kept.lock().await;
        if let Some((at, list)) = kept.as_ref() {
            if at.elapsed() < KEEP_FOR {
                return list.clone();
            }
        }
        let found = self.search().await;
        *kept = Some((Instant::now(), found.clone()));
        found
    }

    async fn search(&self) -> Vec<Neighbor> {
        let client =
            hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
                .pool_max_idle_per_host(0)
                .build_http::<Full<Bytes>>();
        let mut asks = tokio::task::JoinSet::new();
        for &port in &self.ports {
            let client = client.clone();
            asks.spawn(async move { ask(&client, port).await });
        }
        let mut found = Vec::new();
        while let Some(joined) = asks.join_next().await {
            match joined {
                Ok(Some(neighbor)) => found.push(neighbor),
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "a neighbor search task failed"),
            }
        }
        found.sort_by_key(|n| n.port);
        found
    }
}

type Client = hyper_util::client::legacy::Client<
    hyper_util::client::legacy::connect::HttpConnector,
    Full<Bytes>,
>;

/// The neighbor on `port`, or `None` when none answers in time.
async fn ask(client: &Client, port: u16) -> Option<Neighbor> {
    match tokio::time::timeout(ASK_TIMEOUT, fetch(client, port)).await {
        Ok(Ok(found)) => found,
        Ok(Err(e)) => {
            tracing::debug!(port, error = %format!("{e:#}"), "no neighbor on this port");
            None
        }
        Err(_) => {
            tracing::debug!(port, "no neighbor answered in time");
            None
        }
    }
}

async fn fetch(client: &Client, port: u16) -> Result<Option<Neighbor>> {
    let req = Request::get(format!("http://127.0.0.1:{port}/api/neighbor"))
        .body(Full::new(Bytes::new()))
        .context("building the neighbor request")?;
    let resp = client
        .request(req)
        .await
        .with_context(|| format!("asking port {port}"))?;
    if resp.status() != StatusCode::OK {
        return Ok(None);
    }
    let body = http_body_util::Limited::new(resp.into_body(), MAX_REPLY)
        .collect()
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("reading the reply of port {port}"))?
        .to_bytes();
    let told: Neighbor = serde_json::from_slice(&body)
        .with_context(|| format!("reading the neighbor of port {port}"))?;
    // The port that answered is the one a link must name.
    Ok(plausible(&told).then_some(Neighbor { port, ..told }))
}

/// Whether a reply's text fields are short and non-empty: another account wrote them.
fn plausible(n: &Neighbor) -> bool {
    [&n.name, &n.avatar]
        .iter()
        .all(|f| !f.is_empty() && f.chars().count() <= MAX_FIELD_CHARS)
}

/// The log line of the first read that finds a neighbor.
pub const NEIGHBOR_LOG_LINE: &str = "another account of this computer runs a Ralphy daemon; \
this daemon has no login: turn it on in Security";

/// Remembers that a neighbor was seen, so the warning is logged once.
#[derive(Debug, Default)]
pub struct NeighborWatch(AtomicBool);

impl NeighborWatch {
    /// True only on the first read that finds a neighbor; the caller logs then.
    pub fn noticed(&self, non_empty: bool) -> bool {
        non_empty && !self.0.swap(true, std::sync::atomic::Ordering::Relaxed)
    }
}

/// The ports a daemon bound to `bound_port` asks: every other port of the range.
pub fn ports_to_ask(bound_port: u16) -> Vec<u16> {
    crate::PORT_RANGE.filter(|p| *p != bound_port).collect()
}

/// The headers a dev tunnel or a proxy adds to a request it forwards.
const FORWARD_HEADERS: [&str; 5] = [
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-real-ip",
];

/// Whether a request came through a dev tunnel or a proxy.
pub fn is_forwarded(headers: &HeaderMap) -> bool {
    FORWARD_HEADERS
        .iter()
        .any(|name| headers.contains_key(*name))
}

/// The hide marker's path inside the store `dir`.
pub fn hide_path_in(dir: &Path) -> PathBuf {
    dir.join(HIDE_MARKER)
}

/// Whether the store `dir` hides this daemon from its neighbors.
pub fn hidden_in(dir: &Path) -> bool {
    hide_path_in(dir).exists()
}

/// Set or clear the hide marker in the store `dir`.
pub fn set_hidden_in(dir: &Path, hide: bool) -> Result<()> {
    crate::auth::set_marker(&hide_path_in(dir), hide)
}

#[cfg(test)]
mod tests;
