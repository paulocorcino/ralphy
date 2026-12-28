//! The audit layer (ADR-0074): it gives each browser its device cookie, hands
//! the device ID to the handlers as a request extension, and records the
//! login, the logout and every request that changes state. It runs inside the
//! auth guard, so it sees only requests the guard let through.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::Response;

use crate::audit::{self, Actor, Audit, Event, EventKind, LoginFailure, ServerFacts};
use crate::cookie::LoginId;
use crate::device::{self, DeviceId};
use crate::dispatch::Verb;
use crate::protocol::Command;

mod engine_named;
mod relayed;
mod verb_line;

pub(crate) use engine_named::EngineNamed;
use relayed::Relayed;
use verb_line::{command_event, upload_event};

/// Mutating paths the layer does not record as an `action`: a peer polls the
/// first every few seconds, so its lines would push every other line out; the
/// next two write their own line. A daemon sends its desk records every
/// minute. A stall report changes nothing and writes its line in
/// `daemon.log`; a stalling page may send several. A command over HTTP writes
/// its own `command` line, as on the command socket.
const NOT_AN_ACTION: &[&str] = &[
    "/api/peer/tree/poll",
    "/api/device/facts",
    "/api/peer/command",
    "/api/peer/desk-records",
    "/api/device/stall",
    "/api/command",
];

/// The request that gives a browser its device cookie (D1). Each page load
/// reads it first. Not a WebSocket upgrade: it answers 101, and a browser may
/// drop a cookie set there.
const MINT_PATH: &str = "/api/session";

/// Who sent a request: a bearer caller, else the browser of `device`.
pub(crate) fn actor_of(headers: &HeaderMap, device: Option<DeviceId>) -> Actor {
    if headers.contains_key(header::AUTHORIZATION) {
        Actor::Bearer
    } else if device.is_some() {
        Actor::Device
    } else {
        Actor::Unknown
    }
}

/// Who sent a request, as the audit layer found it: it reads the request
/// once and hands this to the handlers that write their own lines.
#[derive(Clone, Debug)]
pub(crate) struct Caller {
    pub(crate) device: Option<DeviceId>,
    /// The login the guard found in the session cookie.
    pub(crate) login: Option<LoginId>,
    pub(crate) actor: Actor,
    pub(crate) server: ServerFacts,
    relayed: Option<Relayed>,
}

impl Caller {
    /// A request the audit layer did not see.
    fn unknown() -> Caller {
        Caller {
            device: None,
            login: None,
            actor: Actor::Unknown,
            server: ServerFacts::default(),
            relayed: None,
        }
    }
}

/// Who opened a socket, for the lines it writes in the audit log: the command
/// socket's verbs and the console socket's launches and take-overs.
#[derive(Clone)]
pub(crate) struct SocketAudit {
    pub(crate) audit: Arc<Audit>,
    pub(crate) device: Option<DeviceId>,
    pub(crate) login: Option<LoginId>,
    pub(crate) actor: Actor,
    pub(crate) ip: Option<String>,
    /// The page that another daemon asks for. Only the lines of an Engine verb and
    /// of a shell in a container name it.
    pub(crate) relayed: Option<Relayed>,
}

impl SocketAudit {
    /// The caller the audit layer found for this request.
    pub(crate) fn of(audit: Arc<Audit>, caller: Option<axum::Extension<Caller>>) -> SocketAudit {
        let caller = caller.map_or_else(Caller::unknown, |axum::Extension(c)| c);
        SocketAudit {
            audit,
            device: caller.device,
            login: caller.login,
            actor: caller.actor,
            ip: caller.server.address(),
            relayed: caller.relayed,
        }
    }

    /// Record `verb` when it changes state.
    pub(crate) fn record(&self, verb: Verb, cmd: &Command) {
        if let Some(event) = command_event(verb, cmd, self.device, self.actor, self.ip.clone()) {
            self.record_verb(event);
        }
    }

    /// Record the line of a verb under this socket's login; a use from
    /// another device than the login's own is reported once.
    fn record_verb(&self, mut event: Event) {
        event.login = self.login.map(|l| l.to_string());
        let did = event.verb.clone().unwrap_or_default();
        self.audit.record_use(&event, &did);
    }

    /// Record a `file.upload` part from its reply; only the last part writes.
    pub(crate) fn record_upload(&self, verb: Verb, cmd: &Command, reply: &serde_json::Value) {
        if verb != Verb::FileUpload {
            return;
        }
        if let Some(event) = upload_event(cmd, reply, self.device, self.actor, self.ip.clone()) {
            self.record_verb(event);
        }
    }

    /// Record a console launch or take-over (amendment 2026-10-05).
    pub(crate) fn console(&self, record: &ConsoleRecord) {
        let event = console_event(record, self.device, self.actor, self.ip.clone());
        self.record_console(record, event);
    }

    fn record_console(&self, record: &ConsoleRecord, mut event: Event) {
        event.login = self.login.map(|l| l.to_string());
        match record.kind {
            ConsoleKind::Launch => self.audit.record_use(&event, "console_launch"),
            ConsoleKind::Takeover => self.audit.record(&event),
        }
    }
}

/// What a console launch or take-over records. `agent` is `console` or a
/// vendor, never a startup command; `peer` is the daemon ID of the peer that
/// hosts the session.
#[derive(Clone, Debug)]
pub(crate) struct ConsoleRecord {
    pub(crate) kind: ConsoleKind,
    pub(crate) session: Option<u64>,
    pub(crate) agent: Option<String>,
    pub(crate) repo: Option<String>,
    pub(crate) peer: Option<String>,
    pub(crate) holder: Option<String>,
}

/// The two console events the audit log records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConsoleKind {
    Launch,
    Takeover,
}

/// The line a console launch or take-over writes.
pub(crate) fn console_event(
    record: &ConsoleRecord,
    device: Option<DeviceId>,
    actor: Actor,
    ip: Option<String>,
) -> Event {
    let kind = match record.kind {
        ConsoleKind::Launch => EventKind::ConsoleLaunch,
        ConsoleKind::Takeover => EventKind::ConsoleTakeover,
    };
    let text = |v: &Option<String>| v.as_deref().map(audit::clip).filter(|t| !t.is_empty());
    let mut e = Event::new(kind, device, actor);
    e.session = record.session;
    e.agent = text(&record.agent);
    e.repo = text(&record.repo);
    e.peer = text(&record.peer);
    e.holder = text(&record.holder);
    e.ip = ip;
    e
}

/// What the audit layer holds: the log, and the name of the device cookie.
#[derive(Clone)]
pub(crate) struct AuditLayerState {
    pub(crate) audit: Arc<Audit>,
    pub(crate) device_cookie: String,
}

pub(crate) async fn audit_layer(
    State(AuditLayerState {
        audit,
        device_cookie,
    }): State<AuditLayerState>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let path = req.uri().path().to_owned();
    if !path.starts_with("/api/") && !path.starts_with("/ws") {
        return next.run(req).await;
    }
    // The one request that may mint: the page sends it first, and the other
    // requests of a first visit would each mint an ID of their own.
    let mints = req.method() == Method::GET && path == MINT_PATH;
    // With no key yet, no request carries a device; lines are still written.
    let key = audit.key(mints);
    let cookie_header = req
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok());
    let mut new_cookie = None;
    let from_cookie = key.and_then(|k| k.id_in_cookie_header(&device_cookie, cookie_header));
    let device = match (from_cookie, key) {
        (Some(id), _) => Some(id),
        (None, Some(key)) if mints => {
            let id = DeviceId::mint();
            let secure = super::request_is_https(req.headers());
            new_cookie = Some(device::set_cookie_value(
                &device_cookie,
                &key.sign(id),
                secure,
            ));
            Some(id)
        }
        _ => None,
    };
    if let Some(id) = device {
        req.extensions_mut().insert(id);
    }
    let actor = actor_of(req.headers(), device);
    // The guard runs first and puts the login of a valid session cookie here.
    let login = req.extensions().get::<LoginId>().copied();
    let method = req.method().clone();
    let mut server = ServerFacts::from_headers(req.headers());
    // Present on the TCP listener only (`serve.rs`).
    server.peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip().to_string());
    let relayed = Relayed::of(&path, req.headers(), actor);
    let caller = Caller {
        device,
        login,
        actor,
        server,
        relayed,
    };
    req.extensions_mut().insert(caller.clone());

    let mut resp = next.run(req).await;

    if let Some(mut event) = event_for(&method, &path, resp.status(), &caller) {
        event.login = line_login(&event, login, &resp).map(|l| l.to_string());
        audit.record(&event);
    }
    if let Some(set_cookie) = new_cookie {
        if let Ok(v) = header::HeaderValue::from_str(&set_cookie) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}

/// The login a request's line names: on `login_ok` the login the route
/// started, which it hands back on the response; else the login that sent
/// the request.
fn line_login(event: &Event, sent_by: Option<LoginId>, resp: &Response) -> Option<LoginId> {
    if event.event == EventKind::LoginOk {
        resp.extensions().get::<LoginId>().copied()
    } else {
        sent_by
    }
}

/// The line one finished request writes, or `None`.
fn event_for(method: &Method, path: &str, status: StatusCode, caller: &Caller) -> Option<Event> {
    let Caller {
        device,
        actor,
        ref server,
        ..
    } = *caller;
    let mutating = [Method::POST, Method::PUT, Method::PATCH, Method::DELETE].contains(method);
    if !mutating || !path.starts_with("/api/") || NOT_AN_ACTION.contains(&path) {
        return None;
    }
    let session_event = |kind, reason| {
        let mut e = Event::new(kind, device, actor);
        e.reason = reason;
        e.server = Some(server.clone());
        Some(e)
    };
    match (path, status) {
        ("/api/login", StatusCode::OK) => session_event(EventKind::LoginOk, None),
        ("/api/login", StatusCode::UNAUTHORIZED) => {
            session_event(EventKind::LoginFailed, Some(LoginFailure::BadCredential))
        }
        ("/api/login", StatusCode::TOO_MANY_REQUESTS) => {
            session_event(EventKind::LoginFailed, Some(LoginFailure::Throttled))
        }
        // A login on a daemon with no login enabled (404) is not a login.
        ("/api/login", _) => None,
        ("/api/logout", s) if s.is_success() => session_event(EventKind::Logout, None),
        ("/api/setup/code" | "/api/setup/open", StatusCode::OK) => {
            session_event(EventKind::SetupStarted, None)
        }
        ("/api/setup/finish" | "/api/setup/dismiss", StatusCode::OK) => {
            session_event(EventKind::SetupFinished, None)
        }
        _ => {
            let mut e = Event::new(EventKind::Action, device, actor);
            e.method = Some(method.to_string());
            e.path = Some(path.to_owned());
            e.status = Some(status.as_u16());
            e.ip = server.address();
            Some(e)
        }
    }
}
