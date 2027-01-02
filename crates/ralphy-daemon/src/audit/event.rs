//! The event types of the audit log (ADR-0074 D4): what a line records and
//! who sent the request.

use serde::{Deserialize, Serialize};

use super::{facts, normalize, ServerFacts};
use crate::device::DeviceId;

/// What an event records (D4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EventKind {
    LoginOk,
    LoginFailed,
    Logout,
    DeviceFacts,
    DeviceProfileChanged,
    Action,
    /// A command-socket verb that changes state (D12).
    Command,
    /// A console socket that started a new session, here or on a peer
    /// (amendment 2026-10-05).
    ConsoleLaunch,
    /// A console reattach that asked to take the writer slot (amendment
    /// 2026-10-05).
    ConsoleTakeover,
    /// A console of this daemon ended: one line for each launch, with its
    /// exit code and cause.
    ConsoleEnd,
    /// A login used from a device other than the one that signed in: one
    /// line for each pair of login and device (#717).
    LoginOtherDevice,
    /// The operator said a `login_other_device` pair was their own use: one
    /// line for each pair, which then is no longer a notice (#717).
    LoginNoticeDismissed,
    /// A setup code was traded for a setup cookie (ADR-0102 D12).
    SetupStarted,
    /// The first-run setup was finished (ADR-0102 D12).
    SetupFinished,
}

/// Who sent the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Actor {
    /// A browser with a device cookie.
    Device,
    /// A caller with an `Authorization` header: a peer daemon or a machine
    /// client. The daemon cannot tell which peer sent it (D8).
    Bearer,
    /// Neither, such as a login attempt from a browser with no device cookie.
    Unknown,
}

/// Why a login failed, as far as the response tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LoginFailure {
    /// A wrong or replayed code, or a wrong password: the route answers both
    /// the same way.
    BadCredential,
    Throttled,
}

/// The objects of a removal, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct RemovedCounts {
    pub container: usize,
    pub network: usize,
    pub volume: usize,
    pub image: usize,
}

/// One line of the audit log. A line never holds a request body, a query
/// string, a cookie or an `Authorization` value (D4).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Event {
    /// RFC 3339, UTC.
    pub at: String,
    #[expect(clippy::struct_field_names, reason = "`event` is the JSON key")]
    pub event: EventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// The login ID of the session that sent the request, on every line
    /// written under a login, and on `login_ok` the login it started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
    pub actor: Actor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<LoginFailure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// The request path, never its query string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// On `command`: the verb, never its arguments (D12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verb: Option<String>,
    /// On `login_other_device`: what the login did from the other device,
    /// `console_launch` or the verb.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub did: Option<String>,
    /// On `command`: the project the verb names, as the caller sent it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// The public address alone, on lines that do not carry every server fact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerFacts>,
    /// The tab that reported the device facts (D11), or that opened the
    /// console. Source `client`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    /// On a console event: the session ID, when this daemon knows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<u64>,
    /// On `console_launch`: `console` or the vendor of the agent, never a
    /// startup command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// On a console event: the daemon ID of the peer that hosts the session. On an
    /// Engine verb: that of the peer it was not sent to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
    /// On `console_end`: the child's exit code, when it exited by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u32>,
    /// On `console_end`: `exited` or `closed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<&'static str>,
    /// On the `command` line of a finished `file.upload`: the path the file
    /// took in the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// On the same line: the size of the file in bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// On the same line: `created`, `replaced` or `conflict`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// On the `command` line of an Engine verb: the ID of the engine (ADR-0105 D10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// On the same line: the name of the container, or its ID when this daemon
    /// has not listed it; the name of the project, or the ID of the image.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// On the line of a removal of an image: its tags, as the page showed them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// On the line of a removal: how many objects the operator confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<RemovedCounts>,
    /// On the same line: the name of each confirmed volume.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub volumes: Vec<String>,
    /// On the line of a removal of a container or a project: the ID of each confirmed image.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    /// On the line of a removal: the ID of each confirmed network.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub networks: Vec<String>,
    /// On the line of a removal of several containers: the name of each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub containers: Vec<String>,
    /// On the line of an Engine verb or of a shell in a container that another daemon
    /// relayed: the ID of that daemon, or `unknown` (ADR-0105 D11). `device` is then
    /// the device of its page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relayed_by: Option<String>,
    /// On `device_profile_changed`: the normalized fields that changed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<&'static str>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub normalized: Option<normalize::Normalized>,
    /// The facts as the page reported them, so a line can be normalized
    /// again (D6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<facts::ClientFacts>,
}

impl Event {
    pub(crate) fn new(event: EventKind, device: Option<DeviceId>, actor: Actor) -> Event {
        Event {
            at: ralphy_time::secs_z(jiff::Timestamp::now()),
            event,
            device: device.map(|d| d.to_string()),
            login: None,
            actor,
            reason: None,
            method: None,
            path: None,
            status: None,
            verb: None,
            did: None,
            repo: None,
            ip: None,
            server: None,
            holder: None,
            session: None,
            agent: None,
            peer: None,
            exit_code: None,
            cause: None,
            file: None,
            size: None,
            result: None,
            engine: None,
            target: None,
            tags: Vec::new(),
            items: None,
            volumes: Vec::new(),
            images: Vec::new(),
            networks: Vec::new(),
            containers: Vec::new(),
            relayed_by: None,
            changed: Vec::new(),
            normalized: None,
            client: None,
        }
    }
}
