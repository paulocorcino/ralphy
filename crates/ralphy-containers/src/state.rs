//! The states of an engine (ADR-0105 D7, and the refusal of D6).

use serde::Serialize;

use crate::{EndpointRefused, EngineCause, EngineError, EngineText, TunnelEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EngineState {
    Ready,
    /// This account may not use the engine.
    NoAccess,
    Stopped,
    /// Podman is installed, and its socket is not there.
    SocketOff,
    NotInstalled,
    /// Something is at the address, and it gives no answer that can be read.
    NotReachable,
    /// The address is not one this daemon calls.
    NotSupported,
}

/// What a state alone does not say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EngineReason {
    TimedOut,
    /// The engine answered the call with an error status.
    Refused,
    BadAnswer,
    NoConnection,
    NotOnThisMachine,
    NotOnThisSystem,
}

/// A state and its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) state: EngineState,
    pub(crate) reason: Option<EngineReason>,
    /// How the program of the tunnel failed.
    pub(crate) end: Option<TunnelEnd>,
    pub(crate) text: Option<EngineText>,
}

impl Failure {
    const fn plain(state: EngineState) -> Self {
        Self {
            state,
            reason: None,
            end: None,
            text: None,
        }
    }

    const fn not_reachable(reason: EngineReason) -> Self {
        Self {
            state: EngineState::NotReachable,
            reason: Some(reason),
            end: None,
            text: None,
        }
    }

    /// No failure: the engine is ready.
    pub(crate) const NONE: Self = Self::plain(EngineState::Ready);
    pub(crate) const SOCKET_OFF: Self = Self::plain(EngineState::SocketOff);
}

impl From<EngineError> for Failure {
    fn from(error: EngineError) -> Self {
        let text = error.text().cloned();
        let failure = Self::from(error.cause());
        Self { text, ..failure }
    }
}

impl From<&EngineCause> for Failure {
    fn from(cause: &EngineCause) -> Self {
        match cause {
            EngineCause::NotInstalled => Self::plain(EngineState::NotInstalled),
            EngineCause::NoAccess => Self::plain(EngineState::NoAccess),
            EngineCause::Stopped => Self::plain(EngineState::Stopped),
            EngineCause::TimedOut => Self::not_reachable(EngineReason::TimedOut),
            EngineCause::Refused { .. } | EngineCause::PortInUse | EngineCause::RemovedAtStop => {
                Self::not_reachable(EngineReason::Refused)
            }
            EngineCause::BadAnswer | EngineCause::RemovalUnknown => {
                Self::not_reachable(EngineReason::BadAnswer)
            }
            EngineCause::NotReachable | EngineCause::Ending => {
                Self::not_reachable(EngineReason::NoConnection)
            }
            EngineCause::TunnelFailed(end) | EngineCause::ProgramFailed(end) => Self {
                end: Some(end.clone()),
                ..Self::not_reachable(EngineReason::NoConnection)
            },
        }
    }
}

impl From<EndpointRefused> for Failure {
    fn from(refused: EndpointRefused) -> Self {
        let reason = match refused {
            EndpointRefused::NotOnThisMachine => EngineReason::NotOnThisMachine,
            EndpointRefused::NotOnThisSystem => EngineReason::NotOnThisSystem,
        };
        Self {
            state: EngineState::NotSupported,
            ..Self::not_reachable(reason)
        }
    }
}
