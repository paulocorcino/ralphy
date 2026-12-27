//! Why an engine gave no answer (ADR-0105 D7). No variant holds the text of the
//! engine or of the client: it can quote a value that may not be shown.

use std::error::Error as StdError;
use std::io;

use bollard::errors::Error as ClientError;

use crate::TunnelEnd;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    /// The socket, the pipe or the tunnel program does not exist.
    #[error("the engine is not installed")]
    NotInstalled,
    #[error("this account has no access to the engine")]
    NoAccess,
    /// Nothing listens, or a pipe answers for an engine that does not run.
    #[error("the engine is stopped")]
    Stopped,
    #[error("the engine did not answer in time")]
    TimedOut,
    #[error("the engine refused the call with status {status}")]
    Refused { status: u16 },
    #[error("the answer of the engine could not be read")]
    BadAnswer,
    /// The connection could not be made, or it ended before the answer.
    #[error("the engine API is not reachable")]
    NotReachable,
    /// The program of the engine tunnel failed.
    #[error("the engine tunnel failed: {0}")]
    TunnelFailed(TunnelEnd),
}

impl EngineError {
    pub(crate) fn of(error: &ClientError) -> Self {
        if let ClientError::DockerResponseServerError {
            status_code,
            message,
        } = error
        {
            return refusal(*status_code, message);
        }
        if matches!(error, ClientError::RequestTimeoutError) {
            return Self::TimedOut;
        }
        if matches!(error, ClientError::SocketNotFoundError(_)) {
            return Self::NotInstalled;
        }
        if is_bad_answer(error) {
            return Self::BadAnswer;
        }
        if let Some(end) = tunnel_end(error) {
            return Self::TunnelFailed(end.clone());
        }
        io_causes(error).next().map_or(Self::NotReachable, of_io)
    }

    /// The error of an engine that a search reached: its socket or pipe that is
    /// gone now means that it stopped, not that it is not installed.
    pub(crate) fn after_the_search(self) -> Self {
        match self {
            Self::NotInstalled => Self::Stopped,
            other @ (Self::NoAccess
            | Self::Stopped
            | Self::TimedOut
            | Self::Refused { .. }
            | Self::BadAnswer
            | Self::NotReachable
            | Self::TunnelFailed(_)) => other,
        }
    }
}

fn is_bad_answer(error: &ClientError) -> bool {
    matches!(
        error,
        ClientError::JsonDataError { .. }
            | ClientError::JsonSerdeError { .. }
            | ClientError::APIVersionParseError {}
    )
}

/// Docker Desktop answers 500 with no text on the pipe of the engine not in use.
fn refusal(status: u16, message: &str) -> EngineError {
    if status == 500 && message.is_empty() {
        EngineError::Stopped
    } else {
        EngineError::Refused { status }
    }
}

/// The errors under `error`, the nearest first.
fn causes(error: &ClientError) -> impl Iterator<Item = &(dyn StdError + 'static)> {
    // The source of this variant is that of its inner error, not that error.
    let inner: Option<&(dyn StdError + 'static)> = if let ClientError::IOError { err } = error {
        Some(err)
    } else {
        error.source()
    };
    std::iter::successors(inner, |&error| error.source())
}

fn io_causes(error: &ClientError) -> impl Iterator<Item = &io::Error> {
    causes(error).filter_map(|cause| cause.downcast_ref())
}

/// How a tunnel failed during a call. A stream does not say it: `bollard` keeps
/// only the text of an error there.
fn tunnel_end(error: &ClientError) -> Option<&TunnelEnd> {
    io_causes(error).find_map(|io| io.get_ref()?.downcast_ref())
}

fn of_io(error: &io::Error) -> EngineError {
    let known = [
        (io::ErrorKind::NotFound, EngineError::NotInstalled),
        (io::ErrorKind::PermissionDenied, EngineError::NoAccess),
        (io::ErrorKind::ConnectionRefused, EngineError::Stopped),
    ];
    let state = known.into_iter().find(|(known, _)| *known == error.kind());
    state.map_or(EngineError::NotReachable, |(_, state)| state)
}
