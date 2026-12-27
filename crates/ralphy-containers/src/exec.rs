//! A command that the engine runs in a container, to its end.

use std::time::Duration;

use bollard::errors::Error as ClientError;
use bollard::exec::{CreateExecOptions, StartExecOptions, StartExecResults};
use bollard::Docker;
use futures_util::StreamExt as _;

use crate::client::within;
use crate::{Engine, EngineError};

/// The bytes of output that are kept: the program is that of an unknown image.
const LONGEST: usize = 64 * 1024;
/// How often the end of a command is asked for, once its output ended.
const ENDED_EVERY: Duration = Duration::from_millis(50);

/// A command that is made and does not run yet.
pub(crate) struct Exec {
    docker: Docker,
    limit: Duration,
    id: String,
}

impl Engine {
    /// `command` for the container `id`, as the user that a shell there has: it
    /// names no user and asks for no privilege (ADR-0105 D15).
    pub(crate) async fn exec(&self, id: &str, command: Vec<&str>) -> Result<Exec, EngineError> {
        let options = CreateExecOptions {
            attach_stdout: Some(true),
            attach_stderr: Some(true),
            cmd: Some(command),
            ..CreateExecOptions::default()
        };
        let made = self.call(self.docker().create_exec(id, options)).await?;
        let limit = self.limits().operation;
        let docker = self.docker().clone();
        Ok(Exec {
            docker: docker.with_timeout(limit + Duration::from_secs(1)),
            limit,
            id: made.id,
        })
    }
}

impl Exec {
    /// Runs it, and gives the start of what it prints.
    pub(crate) async fn output(&self) -> Result<String, EngineError> {
        within(self.limit, self.read()).await
    }

    async fn read(&self) -> Result<String, ClientError> {
        let options = StartExecOptions::default();
        let started = self.docker.start_exec(&self.id, Some(options)).await?;
        let mut text = Vec::new();
        // The input stays open while the command runs.
        if let StartExecResults::Attached { mut output, input } = started {
            while let Some(part) = output.next().await {
                let part = part?.into_bytes();
                let room = LONGEST.saturating_sub(text.len());
                text.extend(part.into_iter().take(room));
            }
            drop(input);
        }
        Ok(String::from_utf8_lossy(&text).into_owned())
    }

    /// The exit code, once [`Exec::output`] gave the output.
    pub(crate) async fn code(&self) -> Result<Option<i64>, EngineError> {
        within(self.limit, async {
            loop {
                let now = self.docker.inspect_exec(&self.id).await?;
                if now.running != Some(true) {
                    return Ok(now.exit_code);
                }
                tokio::time::sleep(ENDED_EVERY).await;
            }
        })
        .await
    }
}
