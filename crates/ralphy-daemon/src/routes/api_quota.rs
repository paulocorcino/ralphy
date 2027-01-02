//! `GET /api/quota?repo=<repo key>` and `GET /api/quota?local=1`: the plan
//! quota of this daemon's agents (ADR-0098 D1, D4, D6). The reply is the
//! stored quota reading of each agent with a quota, and never waits for a
//! read: a request is the interest that makes a read due, and the read runs
//! on a task of its own. A project of a peer daemon gets that peer's reply
//! ([`peer`]), and never a local value (D1).

use std::borrow::Cow;
use std::sync::{Arc, PoisonError};

use axum::extract::Query;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use jiff::Timestamp;

use super::RouterShared;
use crate::attention::tick::Runs;
use crate::dispatch::agent_flag;
use crate::fleet::{self, Route};
use crate::quota::{self, QuotaState, Runner, Shown};
use crate::session::SessionManager;

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct QuotaQuery {
    pub(crate) repo: Option<String>,
    pub(crate) local: Option<u32>,
}

/// The reply of the route.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct QuotaReply {
    pub(crate) enabled: bool,
    pub(crate) agents: Vec<AgentReply>,
}

impl QuotaReply {
    /// The reply with no agent, while the plan quota is on.
    pub(crate) fn none() -> Self {
        Self {
            enabled: true,
            agents: Vec::new(),
        }
    }
}

/// One agent with a quota in the reply.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct AgentReply {
    pub(crate) agent: Cow<'static, str>,
    pub(crate) reading_now: bool,
    pub(crate) reading: Option<Shown>,
}

/// What the route reads.
#[derive(Clone)]
pub(crate) struct QuotaShared {
    pub(crate) state: Arc<QuotaState>,
    /// `None`: a store with no folder, which reads nothing.
    pub(crate) runner: Option<Arc<Runner>>,
    pub(crate) sessions: Arc<SessionManager>,
    pub(crate) daemon_id: Option<String>,
    /// The runs of the last attention tick.
    pub(crate) runs: Runs,
}

/// Whether `query` asks for this daemon's own agents: `?local=1`, no
/// project, or a project of this daemon.
fn asks_this_daemon(query: &QuotaQuery, daemon_id: Option<&str>) -> bool {
    if query.local == Some(1) {
        return true;
    }
    query.repo.as_deref().is_none_or(|repo| {
        matches!(
            fleet::route(repo, daemon_id.unwrap_or_default(), &[]),
            Route::Local { .. }
        )
    })
}

/// The reply to `query` at `now`. A request for this daemon's agents marks
/// interest and starts each read that is due.
pub(crate) fn answer(q: &QuotaShared, query: &QuotaQuery, now: Timestamp) -> QuotaReply {
    if !q.state.enabled() {
        return QuotaReply {
            enabled: false,
            agents: Vec::new(),
        };
    }
    if !asks_this_daemon(query, q.daemon_id.as_deref()) {
        return QuotaReply::none();
    }
    q.state.asked(now);
    if let Some(runner) = &q.runner {
        let sessions = q.sessions.list();
        let live = quota::live_agents(sessions.iter().map(|s| s.agent.as_str()));
        drop(q.state.tick_due(now, runner, &live));
    }
    quota::refusal::look(&q.state, &q.sessions);
    let mut reply = reply(&q.state, now);
    mark_waiting_runs(&mut reply, &q.runs);
    reply
}

/// An agent whose run waits for the end of a limit is refused too.
fn mark_waiting_runs(reply: &mut QuotaReply, runs: &Runs) {
    let runs = runs.lock().unwrap_or_else(PoisonError::into_inner);
    for row in &mut reply.agents {
        if let Some(shown) = &mut row.reading {
            shown.refused |= quota::refusal::a_run_waits(&row.agent, &runs.live);
        }
    }
}

/// What `state` shows of each agent with a quota at `now`.
pub(crate) fn reply(state: &QuotaState, now: Timestamp) -> QuotaReply {
    let agents = crate::roster::quota_agents()
        .into_iter()
        .map(|agent| {
            let shown = state.shown(agent, now);
            AgentReply {
                agent: Cow::Borrowed(agent_flag(agent)),
                reading_now: shown.reading_now,
                reading: shown.reading,
            }
        })
        .collect();
    QuotaReply {
        enabled: true,
        agents,
    }
}

/// The quota route. With `tick`, the daemon also reads every
/// [`quota::TICK`] the agents that are due, until it stops.
pub(crate) fn quota_routes(s: &RouterShared, tick: bool) -> Router {
    let q = QuotaShared {
        state: Arc::clone(&s.quota),
        runner: quota::runner_beside(&s.registry_path),
        sessions: Arc::clone(&s.sessions),
        daemon_id: s.daemon_id.clone(),
        runs: Arc::clone(&s.runs),
    };
    if let Some(runner) = &q.runner {
        q.state.attach(&runner.store);
    }
    if let (true, Some(runner), Ok(runtime)) =
        (tick, &q.runner, tokio::runtime::Handle::try_current())
    {
        runtime.spawn(quota::tick_until_stopped(
            Arc::clone(&q.state),
            Arc::clone(runner),
            Arc::clone(&q.sessions),
            s.shutdown.clone(),
        ));
    }
    let peers_dir = s.peers_dir.clone();
    Router::new().route(
        "/api/quota",
        get(move |Query(query): Query<QuotaQuery>| {
            let (q, peers_dir) = (q.clone(), peers_dir.clone());
            async move {
                match peer::holder(&q, &peers_dir, &query).await {
                    Some(holder) => peer::ask(&holder).await,
                    None => Json(answer(&q, &query, Timestamp::now())).into_response(),
                }
            }
        }),
    )
}

mod peer;
#[cfg(test)]
mod tests;
