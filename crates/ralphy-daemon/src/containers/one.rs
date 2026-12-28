//! The reads of one container (ADR-0105 D9, D13): its detail, and the end of its
//! log follow. Its origin is read in the same way.

use ralphy_containers::{ContainerDetail, Engine, EngineAnswer, EngineCause};
use ralphy_containers::{EngineError, EngineKind, EngineReason, EngineState, EngineText};
use tokio::time::Instant;

use super::{followed, Containers, EngineKey, ObjectId, Search};

/// What a read of one container gives.
#[derive(Debug, serde::Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub(crate) enum OneRead<T> {
    /// The fields of `T` are beside the state.
    Ready(T),
    /// The engine has no container with this ID.
    NoContainer,
    /// The engine has no image, volume or network with this ID.
    NoObject,
    /// This daemon has no engine with this ID.
    NoEngine,
    NotRead {
        failure: Failure,
    },
    /// The operator turned the view off: no engine was called.
    Off,
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct Detail {
    container: Box<ContainerDetail>,
}

/// Why the engine gave no answer, in the words of the list.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Failure {
    state: EngineState,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<EngineReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) engine_text: Option<EngineText>,
    /// The name of the container that the read failed on.
    #[serde(skip_serializing_if = "Option::is_none")]
    container: Option<String>,
}

impl From<EngineAnswer> for Failure {
    fn from(answer: EngineAnswer) -> Self {
        Self {
            state: answer.state,
            reason: answer.reason,
            code: answer.code,
            engine_text: answer.engine_text,
            container: None,
        }
    }
}

/// Why a log follow ended: the `reason` of its last frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum LogEnd {
    /// The container does not run, and the page has all its log.
    Ended,
    NoContainer,
    NoEngine,
    /// The engine does not answer.
    EngineLost,
    /// The operator turned the view off.
    Off,
}

impl From<EngineError> for LogEnd {
    fn from(error: EngineError) -> Self {
        if is_gone(&error) {
            Self::NoContainer
        } else {
            Self::EngineLost
        }
    }
}

fn is_gone(error: &EngineError) -> bool {
    *error.cause() == EngineCause::Refused { status: 404 }
}

/// An engine of the view, with its client or its last failure.
pub(super) type Client = (followed::Row, Result<Engine, Box<EngineAnswer>>);

impl Containers {
    /// The container `id` of `engine` now.
    pub(crate) async fn detail(
        &self,
        engine: &EngineKey,
        id: &ObjectId,
    ) -> anyhow::Result<OneRead<Detail>> {
        let read = self.read_one(engine, async |kind, client| {
            let container = Box::new(client.detail(kind, id.as_str()).await?);
            Ok(Detail { container })
        });
        read.await
    }

    /// What `read` gives for one container of `engine`.
    pub(super) async fn read_one<T>(
        &self,
        engine: &EngineKey,
        read: impl AsyncFnOnce(EngineKind, &Engine) -> Result<T, EngineError>,
    ) -> anyhow::Result<OneRead<T>> {
        if !self.enabled() {
            return Ok(OneRead::Off);
        }
        let (row, client) = match self.client(engine).await? {
            Some((row, Ok(client))) => (row, client),
            Some((_, Err(failure))) => {
                let failure = (*failure).into();
                return Ok(OneRead::NotRead { failure });
            }
            None => return Ok(OneRead::NoEngine),
        };
        let Some(kind) = row.kind() else {
            return Ok(OneRead::NoEngine);
        };
        Ok(match read(kind, &client).await {
            Ok(read) => OneRead::Ready(read),
            Err(error) if is_gone(&error) => OneRead::NoContainer,
            Err(error) => {
                let container = error.container().map(str::to_owned);
                let failure = Failure {
                    container,
                    ..row.unread(error).into()
                };
                OneRead::NotRead { failure }
            }
        })
    }

    /// The client of `engine` for a log follow, or why there is none.
    pub(crate) async fn log_client(&self, engine: &EngineKey) -> Result<Engine, LogEnd> {
        if !self.enabled() {
            return Err(LogEnd::Off);
        }
        match self.client(engine).await {
            Ok(Some((_, Ok(client)))) => Ok(client),
            Ok(Some((_, Err(_failure)))) => Err(LogEnd::EngineLost),
            Ok(None) => Err(LogEnd::NoEngine),
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "no engine for a log");
                Err(LogEnd::EngineLost)
            }
        }
    }

    /// Waits until the log of a container cannot be followed on `engine`: a quiet
    /// stream does not say that the engine is gone.
    pub(crate) async fn log_lost(&self, engine: &Engine) -> LogEnd {
        let limits = self.search.limits();
        // The engine has the time of one call to send the first lines.
        let mut check = Instant::now() + limits.call;
        loop {
            tokio::time::sleep(limits.watch.load).await;
            if !self.enabled() {
                return LogEnd::Off;
            }
            if Instant::now() < check {
                continue;
            }
            if engine.ping().await.is_err() {
                return LogEnd::EngineLost;
            }
            check = Instant::now() + limits.watch.ping;
        }
    }

    /// `None` when this daemon has no engine with this ID.
    pub(super) async fn client(&self, engine: &EngineKey) -> anyhow::Result<Option<Client>> {
        let found = self.found_by(Search::Kept).await?;
        let mut rows = followed::rows(&found, &self.followed()).into_iter();
        Ok(rows.find_map(|row| {
            let client = row.client_of(engine.as_str())?;
            Some((row, client))
        }))
    }
}
