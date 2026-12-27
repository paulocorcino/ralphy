//! The operations on one container (ADR-0105 D10), and the name that the audit
//! log gives it.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use ralphy_containers::{ContainerOperation, EngineAnswer, EngineError};

use super::{Containers, EngineKey, ObjectId};

/// Why an operation was not done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotDone {
    /// The operator turned the view off: no engine was called.
    Off,
    /// This daemon has no engine with this ID.
    NoEngine,
    /// The engine has no container with this ID.
    NoContainer,
    /// The engine answered with this error status. Its text is not given out: it
    /// can quote an argument or a path that may not be shown (ADR-0105 D17).
    Refused(u16),
    /// The engine may still do it.
    TimedOut,
    NotReachable,
}

impl From<EngineError> for NotDone {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Refused { status: 404 } => Self::NoContainer,
            EngineError::Refused { status } => Self::Refused(status),
            EngineError::TimedOut => Self::TimedOut,
            EngineError::NotInstalled
            | EngineError::NoAccess
            | EngineError::Stopped
            | EngineError::BadAnswer
            | EngineError::NotReachable
            | EngineError::TunnelFailed(_) => Self::NotReachable,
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
        if !self.enabled() {
            return Err(NotDone::Off);
        }
        let client = match self.client(engine).await {
            Ok(Some((_, Ok(client)))) => client,
            Ok(Some((_, Err(_failure)))) => return Err(NotDone::NotReachable),
            Ok(None) => return Err(NotDone::NoEngine),
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "no engine for an operation");
                return Err(NotDone::NotReachable);
            }
        };
        client.operate(id.as_str(), operation).await?;
        // A limited engine may send no event, and a page shows its list too.
        let changed = Some(engine.as_str().to_owned());
        self.feed.known().send_modify(|known| known.change(changed));
        Ok(())
    }
}
