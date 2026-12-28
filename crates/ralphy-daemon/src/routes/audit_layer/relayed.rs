//! Who asked, when another daemon relays an Engine verb or a console of an engine for
//! one of its pages (ADR-0105 D11): the operator's rights, and the names in the line.

use axum::http::HeaderMap;

use super::verb_line::engine_event;
use super::{console_event, ConsoleRecord, SocketAudit};
use crate::audit::{self, Actor, Event};
use crate::device::DeviceId;
use crate::peer::client::{ForPage, RELAYED_BY, RELAYED_DEVICE};
use crate::protocol::Command;

/// The requests that can be of such a relay: an Engine verb, and the page socket of a
/// shell. On every other one the headers say nothing.
const RELAYS: [&str; 2] = ["/api/peer/command", "/ws"];
const UNKNOWN: &str = "unknown";

/// The page of another daemon, as that daemon names it.
#[derive(Clone, Debug)]
pub(crate) struct Relayed {
    /// `None` for a page with no device, or an ID that has not the shape of one.
    device: Option<DeviceId>,
    /// The daemon that relays, or [`UNKNOWN`].
    by: String,
}

impl Relayed {
    /// `None` when the request is of no such relay. Only a machine bearer can relay: a
    /// page can write any header.
    pub(super) fn of(path: &str, headers: &HeaderMap, actor: Actor) -> Option<Self> {
        if actor != Actor::Bearer || !RELAYS.contains(&path) {
            return None;
        }
        let text = |name: &str| Some(audit::clip(headers.get(name)?.to_str().ok()?));
        headers.get(RELAYED_DEVICE)?;
        let is_daemon = |id: &String| id.parse::<ulid::Ulid>().is_ok();
        let by = text(RELAYED_BY).filter(is_daemon);
        Some(Self {
            device: text(RELAYED_DEVICE).and_then(|id| DeviceId::parse(&id)),
            by: by.unwrap_or_else(|| UNKNOWN.to_owned()),
        })
    }

    fn name_in(&self, event: &mut Event) {
        event.device = self.device.map(|device| device.to_string());
        event.relayed_by = Some(self.by.clone());
    }
}

impl SocketAudit {
    /// Whether an operator asks: a page of this daemon, or one of a daemon that relays.
    pub(crate) fn is_operator(&self) -> bool {
        self.actor != Actor::Bearer || self.relayed.is_some()
    }

    /// What the relay of a request by this daemon, `own`, says of its page; `None`
    /// when no page asks.
    pub(crate) fn for_page(&self, own: &str) -> Option<ForPage> {
        (self.actor != Actor::Bearer).then(|| ForPage::new(self.device, own))
    }

    /// Record an Engine verb: `target` is the engine and the container.
    pub(crate) fn record_engine(&self, cmd: &Command, target: Option<(&str, &str)>) {
        self.record_verb(self.engine_line(cmd, target));
    }

    /// Record an Engine verb that did not reach the peer `peer`, which has no line of it.
    pub(crate) fn record_not_sent(&self, cmd: &Command, target: (&str, &str), peer: &str) {
        let mut event = self.engine_line(cmd, Some(target));
        event.peer = Some(peer.to_owned());
        self.record_verb(event);
    }

    fn engine_line(&self, cmd: &Command, target: Option<(&str, &str)>) -> Event {
        let mut event = engine_event(cmd, target, self.device, self.actor, self.ip.clone());
        if let Some(relayed) = &self.relayed {
            relayed.name_in(&mut event);
        }
        event
    }

    /// Record a console of an engine that did not reach its peer: `target` is the engine,
    /// and the container or the image.
    pub(crate) fn engine_not_sent(&self, record: &ConsoleRecord, target: (&str, &str)) {
        let mut event = console_event(record, self.device, self.actor, self.ip.clone());
        event.engine = Some(audit::clip(target.0));
        event.target = Some(audit::clip(target.1));
        self.record_console(record, event);
    }

    /// Record the launch of a shell in a container.
    pub(crate) fn container_shell(&self, record: &ConsoleRecord) {
        self.record_of_engine(record, None);
    }

    /// Record the pull of an image: `target` is the engine and the name of the image,
    /// which has no user name and no password by its grammar.
    pub(crate) fn image_pull(&self, record: &ConsoleRecord, target: (&str, &str)) {
        self.record_of_engine(record, Some(target));
    }

    fn record_of_engine(&self, record: &ConsoleRecord, target: Option<(&str, &str)>) {
        let mut event = console_event(record, self.device, self.actor, self.ip.clone());
        if let Some((engine, named)) = target {
            event.engine = Some(audit::clip(engine));
            event.target = Some(audit::clip(named));
        }
        if let Some(relayed) = &self.relayed {
            relayed.name_in(&mut event);
        }
        self.record_console(record, event);
    }
}
