//! The Telegram state of this daemon (docs/adr/0085 D14): whether it sends
//! the console messages itself, sends nothing, or leaves them to the main
//! daemon of its host. It comes from the Telegram config, which is read again
//! each time it is asked for: the operator can run `ralphy telegram setup`
//! while the daemon runs. `GET /api/telegram` serves it and `ralphy doctor`
//! prints it.
//!
//! A main daemon that sends claims each of its peers (`POST
//! /api/telegram/main`, `peer::telegram_claim`). While a claim is less than
//! `CLAIM_HOLDS` old the peer is [`TelegramState::ThroughMain`], whatever its
//! own config says, so one request is one message.

use std::path::Path;
use std::time::SystemTime;

mod bot;
pub mod legacy;
pub mod store;

pub(crate) use bot::bot_or_reason;
pub use bot::{bot_at, capture_env_token, config_path, config_path_in, Bot};

pub(crate) use crate::main_claim::{holder_at, SharedClaim};

/// What this daemon does with a console request that waits for an operator
/// who is away. Matched exhaustively.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum TelegramState {
    /// No message is sent. `why` is `None` from an older daemon, which does
    /// not say (ADR-0085 D14, amendment of 2026-11-03).
    Off {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<OffReason>,
    },
    /// This daemon sends the messages.
    Sends,
    /// The main daemon `main` sends the messages of this daemon.
    ThroughMain { main: String },
}

/// Why a daemon sends no message. A fixed word, never error text: a parse
/// error quotes the line it failed on, which may hold the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OffReason {
    /// No settings file, or no token in it.
    NotSetUp,
    /// A token, but no chat captured yet.
    NoChat,
    /// The settings file cannot be read or parsed.
    Unreadable,
    /// The daemon store has no path.
    NoStore,
}

impl OffReason {
    /// The reason as a short phrase, after "off: ".
    pub fn text(self) -> &'static str {
        match self {
            OffReason::NotSetUp => "no bot is set up",
            OffReason::NoChat => "the bot has no chat yet",
            OffReason::Unreadable => "the Telegram settings file cannot be read",
            OffReason::NoStore => "the daemon store cannot be found",
        }
    }

    /// Whether the operator has something to fix: no bot at all is a choice.
    pub fn is_fault(self) -> bool {
        !matches!(self, OffReason::NotSetUp)
    }
}

impl TelegramState {
    /// The daemon is off for `why`.
    pub fn off(why: OffReason) -> Self {
        TelegramState::Off { why: Some(why) }
    }

    /// The state as a short line of text, after "Telegram: ".
    pub fn text(&self) -> String {
        self.text_naming(None)
    }

    /// [`TelegramState::text`], with the main daemon named by `main_name`
    /// when it is known, else by its id.
    pub fn text_naming(&self, main_name: Option<&str>) -> String {
        match self {
            TelegramState::Off { why: None } => "off".to_owned(),
            TelegramState::Off { why: Some(why) } => format!("off: {}", why.text()),
            TelegramState::Sends => "sends from this machine".to_owned(),
            TelegramState::ThroughMain { main } => {
                format!(
                    "sends through the main daemon {}",
                    main_name.unwrap_or(main)
                )
            }
        }
    }

    /// Whether the operator has something to fix.
    pub fn is_fault(&self) -> bool {
        match self {
            TelegramState::Off { why: Some(why) } => why.is_fault(),
            TelegramState::Off { why: None }
            | TelegramState::Sends
            | TelegramState::ThroughMain { .. } => false,
        }
    }
}

/// The reply of `GET /api/telegram`: this daemon's state and, in the joined
/// reply, the state of each peer and the peers that did not answer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetTelegram {
    #[serde(flatten)]
    pub state: TelegramState,
    /// The name of the main daemon, when the daemon that answers knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peers: Vec<PeerTelegram>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unanswered: Vec<PeerName>,
}

impl FleetTelegram {
    /// The state of one daemon, with no peer.
    pub fn alone(state: TelegramState) -> Self {
        FleetTelegram {
            state,
            main_name: None,
            peers: Vec::new(),
            unanswered: Vec::new(),
        }
    }
}

/// One peer's state in the joined reply.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PeerTelegram {
    #[serde(flatten)]
    pub peer: PeerName,
    #[serde(flatten)]
    pub state: TelegramState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_name: Option<String>,
}

/// Who a peer is, as its descriptor names it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PeerName {
    pub daemon_id: String,
    #[serde(default)]
    pub name: String,
    pub environment: String,
}

/// The state of the config at `path`. A config that cannot be read is
/// logged and is `Off`. Only the outer message of the error is logged: the
/// parser quotes the line it failed on, which may hold the token.
pub fn state_at(path: &Path) -> TelegramState {
    match bot_or_reason(path) {
        Ok(Ok(_)) => TelegramState::Sends,
        Ok(Err(why)) => TelegramState::off(why),
        Err(e) => {
            tracing::warn!(error = %e, "the Telegram config could not be read");
            TelegramState::off(OffReason::Unreadable)
        }
    }
}

/// The last state a daemon logged, so its state is logged once at start and
/// again only when it changes.
#[derive(Debug, Default)]
pub(crate) struct StateLog {
    last: Option<TelegramState>,
}

impl StateLog {
    /// Log `state`, read from the config at `config`, when it is not the last
    /// one logged. The answer is whether it was logged.
    pub(crate) fn note(&mut self, state: TelegramState, config: &Path) -> bool {
        if self.last.as_ref() == Some(&state) {
            return false;
        }
        tracing::info!(config = %config.display(), "Telegram: {}", state.text());
        self.last = Some(state);
        true
    }
}

/// The state of this daemon at `now`: a claim that holds wins over the
/// config at `path`, so a peer with its own bot sends no second message.
pub(crate) fn state_with(path: &Path, claim: &SharedClaim, now: SystemTime) -> TelegramState {
    match holder_at(claim, now) {
        Some(main) => TelegramState::ThroughMain { main },
        None => state_at(path),
    }
}

#[cfg(test)]
mod tests;
