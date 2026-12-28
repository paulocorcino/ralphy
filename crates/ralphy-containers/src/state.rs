//! The states of an engine (ADR-0105 D7, and the refusal of D6).

use serde::Serialize;

use crate::{EndpointRefused, EngineError, TunnelEnd};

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
}

impl Failure {
    const fn plain(state: EngineState) -> Self {
        Self {
            state,
            reason: None,
            end: None,
        }
    }

    const fn not_reachable(reason: EngineReason) -> Self {
        Self {
            state: EngineState::NotReachable,
            reason: Some(reason),
            end: None,
        }
    }

    /// No failure: the engine is ready.
    pub(crate) const NONE: Self = Self::plain(EngineState::Ready);
    pub(crate) const SOCKET_OFF: Self = Self::plain(EngineState::SocketOff);
}

impl From<EngineError> for Failure {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::NotInstalled => Self::plain(EngineState::NotInstalled),
            EngineError::NoAccess => Self::plain(EngineState::NoAccess),
            EngineError::Stopped => Self::plain(EngineState::Stopped),
            EngineError::TimedOut => Self::not_reachable(EngineReason::TimedOut),
            EngineError::Refused { .. } => Self::not_reachable(EngineReason::Refused),
            EngineError::BadAnswer => Self::not_reachable(EngineReason::BadAnswer),
            EngineError::NotReachable => Self::not_reachable(EngineReason::NoConnection),
            EngineError::TunnelFailed(end) => Self {
                end: Some(end),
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
            reason: Some(reason),
            end: None,
        }
    }
}
