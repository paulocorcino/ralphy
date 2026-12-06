//! `GET /api/shell-env`: whether this daemon resolved the shell environment,
//! the reason when it did not, and the names it adds. Never a value.
// ADR-0032 amendment of 2026-12-06.

use axum::routing::get;
use axum::{Json, Router};

use super::RouterShared;
use crate::shell_env::{self, ShellEnvState, ShellEnvStatus};

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum StateName {
    Resolved,
    Failed,
    Pending,
    NotUsed,
}

#[derive(serde::Serialize)]
struct Reply {
    state: StateName,
    reason: Option<String>,
    names: Vec<String>,
}

fn reply(status: ShellEnvStatus) -> Reply {
    let state = match status.state {
        ShellEnvState::Resolved => StateName::Resolved,
        ShellEnvState::Failed => StateName::Failed,
        ShellEnvState::Pending => StateName::Pending,
        ShellEnvState::NotUsed => StateName::NotUsed,
    };
    Reply {
        state,
        reason: status.reason,
        names: status.names,
    }
}

pub(crate) fn shell_env_routes(_s: &RouterShared) -> Router {
    Router::new().route(
        "/api/shell-env",
        get(|| async { Json(reply(shell_env::status())) }),
    )
}

#[cfg(test)]
mod tests;
