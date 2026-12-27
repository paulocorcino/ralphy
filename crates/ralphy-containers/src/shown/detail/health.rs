//! The health check of a container. Its command and its output may hold a secret.

use bollard::models::{Health, HealthConfig, HealthStatusEnum, HealthcheckResult};
use serde::Serialize;

use super::seconds;
use crate::shown::Masked;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContainerHealth {
    /// `None` until the container runs.
    pub status: Option<HealthStatus>,
    /// The checks that failed since the last good one.
    pub failing: Option<i64>,
    pub check: Option<Masked>,
    /// The time between two checks; `None` is the default of the engine.
    pub interval_ms: Option<u64>,
    pub last: Option<HealthResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Starting,
    Healthy,
    Unhealthy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HealthResult {
    /// In seconds since the Unix epoch.
    pub ended: Option<i64>,
    pub exit_code: Option<i64>,
    pub output: Option<Masked>,
}

/// `None` when the container has no health check, or turns off that of its image.
pub(super) fn health(set: Option<&HealthConfig>, now: Option<&Health>) -> Option<ContainerHealth> {
    let test = set.and_then(|set| set.test.as_deref()).unwrap_or_default();
    // One word alone is `NONE`: a command has the word that says how it runs.
    let test = Some(test).filter(|test| test.len() > 1);
    let status = now.and_then(|now| now.status).and_then(status);
    if test.is_none() && status.is_none() {
        return None;
    }
    let interval = set.and_then(|set| set.interval);
    let nanos = interval.and_then(|nanos| u64::try_from(nanos).ok());
    Some(ContainerHealth {
        status,
        failing: now.and_then(|now| now.failing_streak),
        check: test.map(Masked::hide),
        interval_ms: nanos.map(|nanos| nanos / 1_000_000).filter(|ms| *ms > 0),
        last: now.and_then(|now| now.log.as_deref()?.last()).map(result),
    })
}

fn status(reported: HealthStatusEnum) -> Option<HealthStatus> {
    match reported {
        HealthStatusEnum::EMPTY | HealthStatusEnum::NONE => None,
        HealthStatusEnum::STARTING => Some(HealthStatus::Starting),
        HealthStatusEnum::HEALTHY => Some(HealthStatus::Healthy),
        HealthStatusEnum::UNHEALTHY => Some(HealthStatus::Unhealthy),
    }
}

fn result(last: &HealthcheckResult) -> HealthResult {
    let output = last.output.as_deref().filter(|text| !text.is_empty());
    HealthResult {
        ended: last.end.as_deref().and_then(seconds),
        exit_code: last.exit_code,
        output: output.map(Masked::hide),
    }
}
