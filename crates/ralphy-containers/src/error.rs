//! Why an engine gave no answer (ADR-0105 D7). No variant holds the text of the
//! engine or of the client: it can quote a value that may not be shown.

use std::error::Error as StdError;
use std::io;

use bollard::errors::Error as ClientError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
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
        io_cause(error).map_or(Self::NotReachable, of_io)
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
            | Self::NotReachable) => other,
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

fn io_cause(error: &ClientError) -> Option<io::ErrorKind> {
    if let ClientError::IOError { err } = error {
        return Some(err.kind());
    }
    let mut cause = error.source();
    while let Some(error) = cause {
        if let Some(io) = error.downcast_ref::<io::Error>() {
            return Some(io.kind());
        }
        cause = error.source();
    }
    None
}

fn of_io(kind: io::ErrorKind) -> EngineError {
    let known = [
        (io::ErrorKind::NotFound, EngineError::NotInstalled),
        (io::ErrorKind::PermissionDenied, EngineError::NoAccess),
        (io::ErrorKind::ConnectionRefused, EngineError::Stopped),
    ];
    let state = known.into_iter().find(|(known, _)| *known == kind);
    state.map_or(EngineError::NotReachable, |(_, state)| state)
}
