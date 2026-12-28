//! The operations on one container (ADR-0105 D10), and the name that the audit
//! log gives it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use ralphy_containers::{ContainerOperation, Engine, EngineAnswer};
use ralphy_containers::{EngineCause, EngineError, EngineText};

use super::followed::Row;
use super::{Containers, Ending, EngineKey, ObjectId};

/// An operation that was not done. Its `Display` is the cause only.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{why}")]
pub(crate) struct NotDone {
    pub(crate) why: Why,
    /// The words of the engine.
    pub(crate) text: Option<EngineText>,
    /// A restart stopped the container and did not start it again.
    pub(crate) left_stopped: bool,
    /// The name of the container that a removal could not read.
    pub(crate) container: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Why {
    /// The operator turned the view off: no engine was called.
    #[error("the containers view is off")]
    Off,
    /// This daemon has no engine with this ID.
    #[error("the engine is not here")]
    NoEngine,
    /// The engine has no container with this ID.
    #[error("the container was removed")]
    NoContainer,
    #[error("a port of the container is already in use")]
    PortInUse,
    /// The engine answered with this error status.
    #[error("the engine refused it with error {0}")]
    Refused(u16),
    /// The engine may still do it.
    #[error("the engine did not answer in time")]
    TimedOut,
    /// The first read of a removal had no answer, so nothing was sent that changes it.
    #[error("the engine did not answer before a removal")]
    NothingSent,
    /// Another removal ran on the engine for the whole time.
    #[error("another removal runs on the engine")]
    RemovalRuns,
    #[error("the engine does not answer")]
    NotReachable,
    #[error("the program of the engine reported an error")]
    ProgramFailed,
    /// A restart would lose the container: the engine removes it when it stops.
    #[error("the container is removed when it stops")]
    RemovedAtStop,
    #[error("nothing says whether a stop removes the container")]
    RemovalUnknown,
    /// The daemon stops, and nothing was begun.
    #[error("the daemon stops")]
    Ending,
}

impl From<Why> for NotDone {
    fn from(why: Why) -> Self {
        Self {
            why,
            text: None,
            left_stopped: false,
            container: None,
        }
    }
}

impl From<EngineError> for NotDone {
    fn from(error: EngineError) -> Self {
        Self {
            why: error.cause().into(),
            text: error.text().cloned(),
            left_stopped: error.is_left_stopped(),
            container: error.container().map(str::to_owned),
        }
    }
}

impl From<&EngineCause> for Why {
    fn from(cause: &EngineCause) -> Self {
        match cause {
            EngineCause::Refused { status: 404 } => Self::NoContainer,
            EngineCause::Refused { status } => Self::Refused(*status),
            EngineCause::PortInUse => Self::PortInUse,
            EngineCause::TimedOut => Self::TimedOut,
            EngineCause::ProgramFailed(_) => Self::ProgramFailed,
            EngineCause::RemovedAtStop => Self::RemovedAtStop,
            EngineCause::RemovalUnknown => Self::RemovalUnknown,
            EngineCause::Ending => Self::Ending,
            EngineCause::NotInstalled
            | EngineCause::NoAccess
            | EngineCause::Stopped
            | EngineCause::BadAnswer
            | EngineCause::NotReachable
            | EngineCause::TunnelFailed(_) => Self::NotReachable,
        }
    }
}

/// The name of each container of the last list, by ID.
#[derive(Debug, Default)]
pub(super) struct Names(Mutex<HashMap<String, String>>);

impl Names {
    pub(super) fn keep(&self, engines: &[EngineAnswer]) {
        let listed = engines.iter().flat_map(|engine| &engine.containers);
        let names = listed.filter_map(|one| Some((one.id.clone(), one.name.clone()?)));
        let names = names.collect();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = names;
    }

    fn of(&self, id: &ObjectId) -> Option<String> {
        let names = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        names.get(id.as_str()).cloned()
    }
}

impl Containers {
    /// The name that the last list gave to the container `id`.
    pub(crate) fn name_of(&self, id: &ObjectId) -> Option<String> {
        self.names.of(id)
    }

    /// Does `operation` on the container `id` of `engine`.
    pub(crate) async fn operate(
        &self,
        engine: &EngineKey,
        id: &ObjectId,
        operation: ContainerOperation,
    ) -> Result<(), NotDone> {
        self.may_begin()?;
        let (row, _) = self.reached(engine).await?;
        let asked = (engine.as_str().to_owned(), id.clone());
        let (ending, known) = (self.ending.clone(), self.feed.known());
        // A page that goes away drops this call, and a restart is a stop and then a start:
        // the operation goes on to its end.
        let done = tokio::spawn(async move {
            let done = to_its_end(&row, (&asked.0, &asked.1), operation, ending).await;
            // Also after a failure: a restart can fail after its stop. A limited engine may
            // send no event, and a page shows its list too.
            known.send_modify(|known| known.change(Some(asked.0)));
            done
        });
        let done = done.await.unwrap_or_else(|stopped| {
            tracing::warn!(%stopped, "an operation on a container stopped");
            Err(Why::NotReachable.into())
        });
        done
    }

    /// Whether something new may be done in a container now.
    pub(super) fn may_begin(&self) -> Result<(), Why> {
        if self.ending.has_begun() {
            return Err(Why::Ending);
        }
        if self.enabled() {
            Ok(())
        } else {
            Err(Why::Off)
        }
    }

    /// The engine `id` of the view, when it answers.
    pub(super) async fn reached(&self, id: &EngineKey) -> Result<(Row, Engine), NotDone> {
        match self.client(id).await {
            Ok(Some((row, Ok(client)))) => Ok((row, client)),
            Ok(Some((_, Err(failure)))) => Err(NotDone {
                text: failure.engine_text,
                ..Why::NotReachable.into()
            }),
            Ok(None) => Err(Why::NoEngine.into()),
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "no engine for an operation");
                Err(Why::NotReachable.into())
            }
        }
    }
}

/// Does `operation` on a container of `row`, also while the daemon stops, but not longer
/// than the stop waits.
async fn to_its_end(
    row: &Row,
    (engine, id): (&str, &ObjectId),
    operation: ContainerOperation,
    ending: Ending,
) -> Result<(), NotDone> {
    let is_ending = || ending.has_begun();
    let left_stopped = AtomicBool::new(false);
    let doing = Box::pin(row.operate(id, operation, &is_ending, &left_stopped));
    let done = ending.clone().or_cut(doing).await;
    let done = done.map(|done| done.map_err(NotDone::from));
    done.unwrap_or_else(|| {
        let container = id.as_str();
        tracing::warn!(
            engine,
            container,
            ?operation,
            "the stop of the daemon cut an operation"
        );
        Err(NotDone {
            left_stopped: left_stopped.load(Ordering::Relaxed),
            ..Why::TimedOut.into()
        })
    })
}
