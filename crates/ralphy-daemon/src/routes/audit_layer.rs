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
use crate::dispatch::{EffectClass, Verb};
use crate::protocol::Command;

/// Mutating paths the layer does not record as an `action`: a peer polls the
/// first every few seconds, so its lines would push every other line out; the
/// next two write their own line. A stall report changes nothing and writes
/// its line in `daemon.log`; a stalling page may send several. A command
/// over HTTP writes its own `command` line, as on the command socket.
const NOT_AN_ACTION: &[&str] = &[
    "/api/peer/tree/poll",
    "/api/device/facts",
    "/api/peer/command",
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

/// The line a command-socket verb writes, or `None` for a verb that only
/// reads (D12). The line names the verb and its project, never the
/// arguments, and it is written when the verb is asked for, before its result.
/// `file.upload` writes its line after the last part instead ([`upload_event`]).
pub(crate) fn command_event(
    verb: Verb,
    cmd: &Command,
    device: Option<DeviceId>,
    actor: Actor,
    ip: Option<String>,
) -> Option<Event> {
    if verb == Verb::FileUpload {
        return None;
    }
    match verb.effect_class() {
        // A vault verb of the Native class changes state: it is recorded (ADR-0092 D10).
        EffectClass::Native if crate::vault::VaultVerb::of(verb).is_some() => {
            Some(verb_event(cmd, device, actor, ip))
        }
        EffectClass::Native | EffectClass::Observe | EffectClass::Query => None,
        EffectClass::Spawn | EffectClass::Mutate | EffectClass::Write => {
            Some(verb_event(cmd, device, actor, ip))
        }
    }
}

fn verb_event(cmd: &Command, device: Option<DeviceId>, actor: Actor, ip: Option<String>) -> Event {
    let mut e = Event::new(EventKind::Command, device, actor);
    e.verb = Some(audit::clip(&cmd.verb));
    e.repo = cmd
        .payload
        .get("repo")
        .and_then(|v| v.as_str())
        .map(audit::clip)
        .filter(|r| !r.is_empty());
    e.ip = ip;
    e
}

/// The line of a `file.upload` part, from its reply: only the last part
/// writes one, with the target, the size and the result (ADR-0036 amendment
/// 2026-10-19). Every other part, and a refusal other than a conflict, writes
/// none.
pub(crate) fn upload_event(
    cmd: &Command,
    reply: &serde_json::Value,
    device: Option<DeviceId>,
    actor: Actor,
    ip: Option<String>,
) -> Option<Event> {
    let text =
        |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_str()).map(str::to_owned);
    let (file, result) = match text(reply, "status").as_deref() {
        Some("ok") => (text(reply, "path")?, text(reply, "result")?),
        _ if text(reply, "reason").as_deref() == Some("conflict") => {
            (text(&cmd.payload, "path")?, "conflict".to_owned())
        }
        _ => return None,
    };
    let mut e = verb_event(cmd, device, actor, ip);
    e.file = Some(audit::clip(&file));
    e.size = cmd.payload.get("total").and_then(serde_json::Value::as_u64);
    e.result = Some(result);
    Some(e)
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
}

impl Caller {
    /// A request the audit layer did not see.
    fn unknown() -> Caller {
        Caller {
            device: None,
            login: None,
            actor: Actor::Unknown,
            server: ServerFacts::default(),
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
        let mut event = console_event(record, self.device, self.actor, self.ip.clone());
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
    let caller = Caller {
        device,
        login,
        actor,
        server,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn command(verb: &str, payload: serde_json::Value) -> Command {
        Command {
            id: 1,
            verb: verb.to_owned(),
            payload,
        }
    }

    #[test]
    fn a_command_that_changes_state_is_a_line_and_a_read_is_not() {
        let switch = command(
            "branch.switch",
            serde_json::json!({"repo": "ralphy", "name": "secret-branch"}),
        );
        let verb = Verb::from_query(&switch.verb).expect("a known verb");
        let line = command_event(verb, &switch, None, Actor::Device, None)
            .expect("a verb that changes state writes a line");
        let json = serde_json::to_value(&line).unwrap();
        assert_eq!(json["event"], "command");
        assert_eq!(json["verb"], "branch.switch");
        assert_eq!(json["repo"], "ralphy");
        assert!(
            !json.to_string().contains("secret-branch"),
            "the arguments stay out: {json}"
        );

        let list = command("branch.list", serde_json::json!({"repo": "ralphy"}));
        let verb = Verb::from_query(&list.verb).expect("a known verb");
        assert!(command_event(verb, &list, None, Actor::Device, None).is_none());
    }

    #[test]
    fn only_the_last_part_of_an_upload_is_a_line() {
        let part = command(
            "file.upload",
            serde_json::json!({
                "repo": "ralphy", "path": "docs/r.pdf", "total": 7,
                "data": "c2VjcmV0"
            }),
        );
        assert!(
            command_event(Verb::FileUpload, &part, None, Actor::Device, None).is_none(),
            "no line when the part is asked for"
        );
        let middle = serde_json::json!({"status": "ok", "received": 3});
        assert!(upload_event(&part, &middle, None, Actor::Device, None).is_none());
        let offset = serde_json::json!({"status": "error", "reason": "offset", "expected": 3});
        assert!(upload_event(&part, &offset, None, Actor::Device, None).is_none());

        let last =
            serde_json::json!({"status": "ok", "path": "docs/r (1).pdf", "result": "created"});
        let json = serde_json::to_value(
            upload_event(&part, &last, None, Actor::Device, None)
                .expect("the last part writes a line"),
        )
        .unwrap();
        assert_eq!(json["verb"], "file.upload");
        assert_eq!(json["file"], "docs/r (1).pdf");
        assert_eq!(json["size"], 7);
        assert_eq!(json["result"], "created");
        assert!(
            !json.to_string().contains("c2VjcmV0"),
            "the bytes stay out: {json}"
        );

        let conflict = serde_json::json!({"status": "error", "reason": "conflict"});
        let json = serde_json::to_value(
            upload_event(&part, &conflict, None, Actor::Device, None)
                .expect("a conflict writes a line"),
        )
        .unwrap();
        assert_eq!(json["file"], "docs/r.pdf");
        assert_eq!(json["result"], "conflict");
    }
}
