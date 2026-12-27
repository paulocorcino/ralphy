//! Dialling a peer (docs/adr/0052 §2): the daemon's HTTP client for its
//! peers, confined to this one seam. The daemon's calls outside the machine
//! go through their own crates: the release watch through `ralphy-release`,
//! the console messages through `ralphy-telegram` (docs/adr/0085 D14).
//!
//! Loopback only, always. A descriptor advertising a routable address is refused
//! before a socket is opened: the whole transport rests on WSL2's
//! `localhostForwarding` relay, so anything that is not `127.0.0.1` is either a
//! mistake or an attempt to make this daemon dial the network for someone.
//!
//! Every dial is bounded by a timeout and its connection task is aborted on
//! EVERY return path — a peer that stops answering mid-body must cost one failed
//! request, not one leaked task per probe.

use std::net::IpAddr;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use axum::body::Bytes;
use axum::http::{header, Request};
use http_body_util::{BodyExt, Full};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Error as WsError;

use super::PeerDescriptor;

mod channel;
mod containers;
mod diagnose;
mod handshake;
mod status;
mod stream;

pub use channel::{open_channel, PeerChannel, PeerEvent};
pub(crate) use channel::{open_channel_with, SILENCE};
pub(crate) use containers::{get_containers, operate, ForPage, NoReply};
pub(crate) use containers::{RELAYED_BY, RELAYED_DEVICE};
use diagnose::diagnose_failed_dial;
pub(crate) use diagnose::transport_failed;
pub use diagnose::{classify_tunnel, classify_unreachable, with_lost};
pub(crate) use handshake::probe_undiagnosed;
pub use status::PeerStatus;
pub use stream::{get_stream, StreamDeadlines, STREAM_DEADLINES};

/// An authenticated WebSocket to another daemon in the local fleet.
pub type PeerSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

#[derive(Debug)]
pub enum SocketError {
    Peer(PeerStatus),
    Http { status: u16, body: String },
}

/// How long a peer has to answer a request. Short on purpose: `/api/fleet`
/// probes every peer on every request, so an absent peer must cost the operator
/// a beat, not a page load.
pub const PEER_TIMEOUT: Duration = Duration::from_secs(2);

/// How long a peer has to send its repository list. Longer than [`PEER_TIMEOUT`]:
/// the list runs `git` in every project, and a WSL peer with a project under
/// `/mnt/c` took 0.6 to 7.6 s (measured 2026-12-11). A peer that is down still
/// fails at connect, after [`PEER_CONNECT_TIMEOUT`].
pub const PEER_REPOS_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a peer has to accept the TCP connection. Shorter than
/// [`PEER_TIMEOUT`], so a peer that is down fails at connect, with the same
/// reason on every platform. Windows refuses a closed loopback port only after
/// about 2 s, while a listening port accepts in under 1 ms (measured with
/// `TcpClient`, Windows 11, 2026-10-04).
pub const PEER_CONNECT_TIMEOUT: Duration = Duration::from_secs(1);

// #536: with equal limits, the connect error and the request timeout raced on
// Windows, and the operator saw one of two reasons for the same stopped peer.
const _: () = assert!(PEER_CONNECT_TIMEOUT.as_millis() < PEER_TIMEOUT.as_millis());

/// Ceiling on a peer's response body. A maximum-size accepted image expands by
/// 4/3 in base64, then rides in a small JSON envelope; derive the cap from that
/// user-visible boundary while still bounding any descriptor-named port.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "MAX_IMAGE_BYTES is 4 MiB, which fits usize on every target"
)]
const MAX_PEER_BODY: usize = (crate::tree::MAX_IMAGE_BYTES as usize).div_ceil(3) * 4 + 1024;

/// Ceiling on the body of `GET /api/cloud-storage/main/vault`: the largest sealed vault file
/// in base64, in a JSON envelope. Only that call reads it; [`MAX_PEER_BODY`] stays as it is.
fn vault_body_cap() -> usize {
    let cap = crate::vault::SEALED_VAULT_LIMIT.div_ceil(3) * 4 + 64 * 1024;
    usize::try_from(cap).unwrap_or(usize::MAX)
}

/// How long a peer has to send the bytes of a vault: about 36 MiB in base64, over loopback.
const VAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a request may take, its body included, and how large a body it may read.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    response_timeout: Duration,
    body_cap: usize,
}

impl Bounds {
    /// `response_timeout`, with the cap of every peer call.
    fn timeout(response_timeout: Duration) -> Bounds {
        Bounds {
            response_timeout,
            body_cap: MAX_PEER_BODY,
        }
    }
}

/// Who this daemon is, for the checks a probe makes before and after dialling.
/// Borrowed: it is read once per probe and never stored.
#[derive(Debug, Clone, Copy)]
pub struct SelfRef<'a> {
    /// The port this daemon's own listener is bound to.
    pub port: u16,
    /// This daemon's `daemon_id`, empty when un-baptized.
    pub daemon_id: &'a str,
}

/// The self-dial gate: `Some(Refused { .. })` when the descriptor points at this
/// daemon's own loopback listener.
///
/// Both daemons default to [`crate::DEFAULT_PORT`], and WSL2's
/// `localhostForwarding` — the relay ADR-0052 §2 depends on — publishes the
/// peer's listener on that same port on the Windows loopback. Whichever daemon
/// starts second loses: if it is the local one it fails to bind and says so, but
/// if it is the peer's relay the loss is silent, and the local daemon then dials
/// `127.0.0.1:<its own port>` and reaches ITSELF.
///
/// That is worth its own refusal because of how it looked without one: the local
/// daemon presented the peer's token to its own auth, was correctly rejected,
/// and reported the peer's credential as rotated — sending the operator to fix a
/// token that was never broken (measured in the #353 capstone). Refusing to dial
/// names the collision instead.
pub fn classify_self_dial(address: &str, port: u16, me: SelfRef<'_>) -> Option<PeerStatus> {
    let loopback = address.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    (loopback && port == me.port).then(|| PeerStatus::Refused {
        why: format!(
            "it announces {address}:{port}, the port of this daemon. \
             A connection there comes back here, so the two cannot work together. \
             Give one of them a different `--port`"
        ),
    })
}

/// The loopback gate: `None` when `address` is a loopback IP and may be dialled,
/// `Some(Refused { .. })` for anything else, including an unparseable address.
pub fn classify_address(address: &str) -> Option<PeerStatus> {
    match address.parse::<IpAddr>() {
        Ok(ip) if ip.is_loopback() => None,
        Ok(ip) => Some(PeerStatus::Refused {
            why: format!("{ip} is not a loopback address"),
        }),
        Err(e) => Some(PeerStatus::Refused {
            why: format!("`{address}` is not an IP address ({e})"),
        }),
    }
}

/// How long an idle pooled connection is kept for the next request. Comfortably
/// longer than the tree poll's 25 s window, so a poller reuses ONE connection
/// instead of leaving a four-minute `TIME_WAIT` behind every cycle.
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

/// Idle connections kept per peer. Enough for the concurrent shapes this daemon
/// actually has — a tree poller, a runs poller, a fleet probe and a couple of
/// reads — without holding sockets a peer has to remember.
const POOL_MAX_IDLE_PER_HOST: usize = 8;

/// The ONE pooled HTTP client behind every peer dial.
///
/// It exists because the alternative was measured: a fresh `TcpStream` and HTTP
/// handshake per request meant every `tree.list`, every probe and every poll cost
/// the DIALLING host an ephemeral port held in `TIME_WAIT` for four minutes. On
/// Windows that pool is 16 384 ports wide and is rejected by 4-tuple, so a live
/// workbench against a WSL peer drained it against that one peer and every later
/// `connect` failed with "address already in use" — the file tree went blank
/// while the peer itself was healthy and answering in 3 ms (2026-09-01).
///
/// Process-wide rather than threaded through the call sites: there is exactly one
/// peer transport per daemon (ADR-0052 §2 — "one dependency, at one seam"), and
/// hyper keys its connections by authority, so the pool IS the seam rather than a
/// dependency of it. Threading it through would put a parameter on fifteen call
/// sites to express a singleton.
fn pool() -> &'static hyper_util::client::legacy::Client<
    hyper_util::client::legacy::connect::HttpConnector,
    Full<Bytes>,
> {
    static POOL: std::sync::OnceLock<
        hyper_util::client::legacy::Client<
            hyper_util::client::legacy::connect::HttpConnector,
            Full<Bytes>,
        >,
    > = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let mut connector = hyper_util::client::legacy::connect::HttpConnector::new();
        // The connect bound that used to be an explicit `timeout` around
        // `TcpStream::connect`. Same promise, now enforced where the pool dials.
        connector.set_connect_timeout(Some(PEER_CONNECT_TIMEOUT));
        connector.set_nodelay(true);
        hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
            .pool_idle_timeout(POOL_IDLE_TIMEOUT)
            .pool_max_idle_per_host(POOL_MAX_IDLE_PER_HOST)
            .build(connector)
    })
}

/// `GET <path>` from `d` over loopback with `d.token` as a bearer credential.
/// Returns the status code and the collected body.
pub async fn get(d: &PeerDescriptor, path: &str) -> Result<(u16, Vec<u8>)> {
    send(d, "GET", path, None, Bounds::timeout(PEER_TIMEOUT)).await
}

/// `GET <path>` from `d` for the bytes of a vault, with the body cap and the timeout of a
/// vault.
pub(crate) async fn get_vault(d: &PeerDescriptor, path: &str) -> Result<(u16, Vec<u8>)> {
    let bounds = Bounds {
        response_timeout: VAULT_TIMEOUT,
        body_cap: vault_body_cap(),
    };
    send(d, "GET", path, None, bounds).await
}

/// `GET /api/repos` from `d`, bounded by [`PEER_REPOS_TIMEOUT`].
pub async fn get_repos(d: &PeerDescriptor) -> Result<(u16, Vec<u8>)> {
    send(
        d,
        "GET",
        "/api/repos",
        None,
        Bounds::timeout(PEER_REPOS_TIMEOUT),
    )
    .await
}

/// `POST <path>` with a JSON body and `d.token` as a bearer credential.
pub async fn post_json(
    d: &PeerDescriptor,
    path: &str,
    body: &serde_json::Value,
) -> Result<(u16, Vec<u8>)> {
    send(
        d,
        "POST",
        path,
        Some(Content {
            json: Some(body),
            extra: &[],
        }),
        Bounds::timeout(PEER_TIMEOUT),
    )
    .await
}

/// JSON POST whose response may legitimately outlive the ordinary peer timeout.
/// Connection establishment remains bounded by [`PEER_CONNECT_TIMEOUT`].
pub async fn post_json_timeout(
    d: &PeerDescriptor,
    path: &str,
    body: &serde_json::Value,
    response_timeout: Duration,
) -> Result<(u16, Vec<u8>)> {
    let body = Content {
        json: Some(body),
        extra: &[],
    };
    send(
        d,
        "POST",
        path,
        Some(body),
        Bounds::timeout(response_timeout),
    )
    .await
}

/// [`post_json_timeout`] with the request headers `extra`, as `(name, value)`.
pub async fn post_json_with(
    d: &PeerDescriptor,
    path: &str,
    body: &serde_json::Value,
    response_timeout: Duration,
    extra: &[(&str, &str)],
) -> Result<(u16, Vec<u8>)> {
    let body = Content {
        json: Some(body),
        extra,
    };
    send(
        d,
        "POST",
        path,
        Some(body),
        Bounds::timeout(response_timeout),
    )
    .await
}

async fn websocket(
    d: &PeerDescriptor,
    path: &str,
    purpose: &str,
    me: SelfRef<'_>,
    extra: &[(&'static str, &str)],
) -> std::result::Result<PeerSocket, SocketError> {
    let status = probe(d, me).await;
    if status != PeerStatus::Reachable {
        return Err(SocketError::Peer(status));
    }
    if let Some(refused) = classify_address(&d.address) {
        return Err(SocketError::Peer(refused));
    }

    let authority = format!("{}:{}", d.address, d.port);
    let stream = tokio::time::timeout(
        PEER_CONNECT_TIMEOUT,
        tokio::net::TcpStream::connect((d.address.as_str(), d.port)),
    )
    .await
    .map_err(|elapsed| {
        SocketError::Peer(PeerStatus::Unreachable {
            why: format!("connecting to {authority} timed out: {elapsed}"),
        })
    })?
    .map_err(|e| {
        SocketError::Peer(PeerStatus::Unreachable {
            why: format!("connecting to {authority}: {e}"),
        })
    })?;

    let uri = format!("ws://{authority}{path}");
    let mut request = uri.into_client_request().map_err(|e| {
        SocketError::Peer(PeerStatus::Unreachable {
            why: format!("building the {purpose} request: {e}"),
        })
    })?;
    let bearer = format!("Bearer {}", d.token);
    let credential = [(header::AUTHORIZATION.as_str(), bearer.as_str())];
    for (name, value) in credential.iter().chain(extra) {
        let value = value.parse().map_err(|e| {
            SocketError::Peer(PeerStatus::Unreachable {
                why: format!("building the header {name}: {e}"),
            })
        })?;
        request.headers_mut().insert(*name, value);
    }

    let (socket, _) = tokio::time::timeout(
        PEER_TIMEOUT,
        tokio_tungstenite::client_async(request, tokio_tungstenite::MaybeTlsStream::Plain(stream)),
    )
    .await
    .map_err(|elapsed| {
        SocketError::Peer(PeerStatus::Unreachable {
            why: format!("{purpose} handshake with {authority} timed out: {elapsed}"),
        })
    })?
    .map_err(|error| match error {
        WsError::Http(response) => SocketError::Http {
            status: response.status().as_u16(),
            body: response
                .body()
                .as_deref()
                .map_or_default(|body| String::from_utf8_lossy(body).into_owned()),
        },
        error @ (WsError::ConnectionClosed
        | WsError::AlreadyClosed
        | WsError::Io(_)
        | WsError::Tls(_)
        | WsError::Capacity(_)
        | WsError::Protocol(_)
        | WsError::WriteBufferFull(_)
        | WsError::Utf8(_)
        | WsError::AttackAttempt
        | WsError::Url(_)
        | WsError::HttpFormat(_)) => SocketError::Peer(PeerStatus::Unreachable {
            why: format!("opening the peer {purpose} at {authority}: {error}"),
        }),
    })?;
    Ok(socket)
}

/// The JSON body of a request, when it has one, with the request headers `extra`.
struct Content<'a> {
    json: Option<&'a serde_json::Value>,
    extra: &'a [(&'a str, &'a str)],
}

async fn send(
    d: &PeerDescriptor,
    method: &str,
    path: &str,
    body: Option<Content<'_>>,
    bounds: Bounds,
) -> Result<(u16, Vec<u8>)> {
    let Bounds {
        response_timeout,
        body_cap,
    } = bounds;
    // Any refusal at all stops the dial — matching only the `Refused` shape would
    // let a future variant fall through and open the socket. The gate fails CLOSED.
    if let Some(refused) = classify_address(&d.address) {
        bail!("{}", refused.diagnosis(&d.environment));
    }
    let authority = format!("{}:{}", d.address, d.port);
    let json = body.as_ref().and_then(|body| body.json);
    let bytes = match json {
        Some(json) => serde_json::to_vec(json).context("encoding the peer request body")?,
        None => Vec::new(),
    };
    // ABSOLUTE uri, unlike the origin-form a raw connection took: the pool picks
    // (and reuses) the connection from the authority, so the authority has to be
    // in the request. `Host` follows from it and is no longer set by hand.
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("http://{authority}{path}"))
        .header(header::AUTHORIZATION, format!("Bearer {}", d.token));
    if json.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    for &(name, value) in body.map_or(&[][..], |body| body.extra) {
        builder = builder.header(name, value);
    }
    let req = builder
        .body(Full::new(Bytes::from(bytes)))
        .context("building the peer request")?;

    let until = tokio::time::Instant::now() + response_timeout;
    let resp = tokio::time::timeout_at(until, pool().request(req))
        .await
        .with_context(|| format!("request to {authority}{path} timed out"))?
        // A peer that is not there is the common case, and it deserves the plain
        // sentence the operator sees in the fleet panel — "connecting to X" — not
        // "requesting X/api/…: client error (Connect)". The pool knows which half
        // failed, so keep saying so.
        .map_err(|e| {
            let what = if e.is_connect() {
                format!("connecting to {authority}")
            } else {
                format!("requesting {authority}{path}")
            };
            anyhow::Error::new(e).context(what)
        })?;
    let status = resp.status().as_u16();
    // Cap the body: `probe` collects from any loopback port a descriptor names,
    // before anything about the answer has been validated.
    let body = tokio::time::timeout_at(
        until,
        http_body_util::Limited::new(resp.into_body(), body_cap).collect(),
    )
    .await
    .with_context(|| format!("reading the body from {authority}{path} timed out"))?
    // `Limited`'s error is a boxed `StdError`, which `anyhow` cannot take a
    // context on directly — carry its message instead of dropping it.
    .map_err(|e| anyhow::anyhow!("{e}"))
    .with_context(|| format!("reading the body from {authority}{path} (cap {body_cap} bytes)"))?
    .to_bytes()
    .to_vec();
    Ok((status, body))
}

/// Probe `d` with the version handshake and classify what came back.
pub async fn probe(d: &PeerDescriptor, me: SelfRef<'_>) -> PeerStatus {
    probe_hello(d, me).await.0
}

/// [`probe`], plus the environment label the peer gave in its handshake when
/// it is reachable. `None` when the peer is not reachable or sent no label.
pub async fn probe_hello(d: &PeerDescriptor, me: SelfRef<'_>) -> (PeerStatus, Option<String>) {
    let mut environment = None;
    let status = handshake::handshake(d, me, &mut environment).await;
    if status != PeerStatus::Reachable {
        environment = None;
    }
    (status, environment)
}
