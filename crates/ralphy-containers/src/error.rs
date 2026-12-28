//! Why an engine gave no answer (ADR-0105 D7), and its own words about it (D17).

use std::error::Error as StdError;
use std::io;

use bollard::errors::Error as ClientError;

use crate::tunnel::ProgramFailed;
use crate::{EngineText, TunnelEnd};

/// Its `Display` is the cause only: the text of the engine never goes in a log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{cause}")]
pub struct EngineError {
    cause: EngineCause,
    text: Option<EngineText>,
    /// A restart stopped the container, and did not start it again.
    left_stopped: bool,
    /// The name of the container that a read of several ones failed on.
    container: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineCause {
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
    /// Another program or container of the host has a port of this container.
    #[error("a port of the container is already in use")]
    PortInUse,
    #[error("the answer of the engine could not be read")]
    BadAnswer,
    /// The connection could not be made, or it ended before the answer.
    #[error("the engine API is not reachable")]
    NotReachable,
    /// The program of the engine tunnel failed.
    #[error("the engine tunnel failed: {0}")]
    TunnelFailed(TunnelEnd),
    /// The program of the engine did not do an operation.
    #[error("the program of the engine failed: {0}")]
    ProgramFailed(TunnelEnd),
    /// A restart would have to stop a container that is then removed.
    #[error("the container is removed when it stops")]
    RemovedAtStop,
    /// A restart would have to stop a container, and nothing says whether it is removed then.
    #[error("nothing says whether a stop removes the container")]
    RemovalUnknown,
    /// The process that asks ends, so it begins nothing more.
    #[error("this program is stopping")]
    Ending,
}

impl From<EngineCause> for EngineError {
    fn from(cause: EngineCause) -> Self {
        Self {
            cause,
            text: None,
            left_stopped: false,
            container: None,
        }
    }
}

impl EngineError {
    pub(crate) fn of(error: &ClientError) -> Self {
        Self {
            text: text_of(error),
            ..EngineCause::of(error).into()
        }
    }

    /// The failure of a program that does an operation, by its code.
    pub(crate) fn of_program(ProgramFailed { end, text }: ProgramFailed) -> Self {
        let cause = EngineCause::of_program(end);
        Self {
            text,
            ..cause.into()
        }
    }

    pub fn cause(&self) -> &EngineCause {
        &self.cause
    }

    /// The words of the engine, of its program or of the connection.
    pub fn text(&self) -> Option<&EngineText> {
        self.text.as_ref()
    }

    /// Whether a restart stopped the container and did not start it again.
    pub fn is_left_stopped(&self) -> bool {
        self.left_stopped
    }

    /// The container that could not be read, when a read of several ones failed on it.
    pub fn container(&self) -> Option<&str> {
        self.container.as_deref()
    }

    /// The same error, of the read of the container with this name.
    pub(crate) fn of_container(self, name: String) -> Self {
        Self {
            container: Some(name),
            ..self
        }
    }

    /// The same error, of a start that came after a stop.
    pub(crate) fn after_a_stop(self) -> Self {
        Self {
            left_stopped: true,
            ..self
        }
    }

    /// The error of an engine that a search reached: its socket or pipe that is
    /// gone now means that it stopped, not that it is not installed.
    pub(crate) fn after_the_search(self) -> Self {
        if self.cause == EngineCause::NotInstalled {
            return Self {
                cause: EngineCause::Stopped,
                ..self
            };
        }
        self
    }

    /// The error of an operation, with the cause that its text names.
    pub(crate) fn of_operation(self) -> Self {
        let is_refused = matches!(self.cause, EngineCause::Refused { .. });
        if is_refused && self.text.as_ref().is_some_and(names_a_used_port) {
            return Self {
                cause: EngineCause::PortInUse,
                ..self
            };
        }
        self
    }
}

/// Docker (28.1.1 has two forms), Podman 3.4.4 and Docker Desktop on Windows say
/// it in these words. A taken address of a network is only "Address already in use".
fn names_a_used_port(text: &EngineText) -> bool {
    let known = [
        "port is already allocated",
        "bind: address already in use",
        "Only one usage of each socket address",
    ];
    let of_docker = ["failed to bind host port", "address already in use"];
    known.iter().any(|words| text.contains(words))
        || of_docker.iter().all(|words| text.contains(words))
}

/// The words about `error`. The body of an answer that could not be read is none:
/// it can hold a value that may not be shown.
fn text_of(error: &ClientError) -> Option<EngineText> {
    if let ClientError::DockerResponseServerError { message, .. } = error {
        // Without a message that it can read, the client gives the whole body.
        let is_body = message.trim_start().starts_with(['{', '[', '<', '"']);
        return (!is_body).then(|| EngineText::of(message)).flatten();
    }
    let is_of_the_connection = matches!(
        error,
        ClientError::SocketNotFoundError(_)
            | ClientError::IOError { .. }
            | ClientError::HyperResponseError { .. }
            | ClientError::HyperLegacyError { .. }
    );
    if !is_of_the_connection {
        return None;
    }
    match program_failed(error) {
        Some(failed) => failed.text.clone(),
        None => EngineText::of(&said_by(causes(error))),
    }
}

/// The texts of `causes`, without one that the text before it already holds.
fn said_by<'a>(causes: impl Iterator<Item = &'a (dyn StdError + 'static)>) -> String {
    let mut said: Vec<String> = Vec::new();
    for cause in causes {
        let text = cause.to_string();
        if !said.last().is_some_and(|before| before.contains(&text)) {
            said.push(text);
        }
    }
    said.join(": ")
}

impl EngineCause {
    /// `wslc` 3.0.5 writes these codes when another program has a port of the container,
    /// and for a container that it does not know (measured).
    fn of_program(end: TunnelEnd) -> Self {
        match &end {
            TunnelEnd::Code(code) if code == "WSAEADDRINUSE" => Self::PortInUse,
            TunnelEnd::Code(code) if code == "WSLC_E_CONTAINER_NOT_FOUND" => {
                Self::Refused { status: 404 }
            }
            TunnelEnd::Code(_) | TunnelEnd::Exit(_) => Self::ProgramFailed(end),
        }
    }

    fn of(error: &ClientError) -> Self {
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
        if let Some(failed) = program_failed(error) {
            return Self::TunnelFailed(failed.end.clone());
        }
        io_causes(error).next().map_or(Self::NotReachable, of_io)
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
fn refusal(status: u16, message: &str) -> EngineCause {
    if status == 500 && message.is_empty() {
        EngineCause::Stopped
    } else {
        EngineCause::Refused { status }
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
fn program_failed(error: &ClientError) -> Option<&ProgramFailed> {
    io_causes(error).find_map(|io| io.get_ref()?.downcast_ref())
}

pub(crate) fn of_io(error: &io::Error) -> EngineCause {
    let known = [
        (io::ErrorKind::NotFound, EngineCause::NotInstalled),
        (io::ErrorKind::PermissionDenied, EngineCause::NoAccess),
        (io::ErrorKind::ConnectionRefused, EngineCause::Stopped),
    ];
    let state = known.into_iter().find(|(known, _)| *known == error.kind());
    state.map_or(EngineCause::NotReachable, |(_, state)| state)
}
