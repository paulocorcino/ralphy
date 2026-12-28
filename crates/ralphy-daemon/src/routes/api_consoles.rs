//! `GET /api/consoles`: the consoles this daemon hosts, each with its
//! processes. `?id=<n>` gives one console and the row of each of its processes.

use std::sync::Arc;

use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use ralphy_proc_util::container::ContainerMode;

use super::RouterShared;
use crate::process_registry::Registry;
use crate::session::{SessionId, SessionInfo, SessionManager};

#[derive(serde::Deserialize)]
pub(crate) struct ConsolesQuery {
    id: Option<SessionId>,
}

/// The body of the route. Each console is resynced and sampled once first, so
/// the answer is the state now and not the state of the last tick. `only`
/// keeps one console and adds its `rows`; `None` when it is not hosted here.
fn consoles_body(
    mode: Option<ContainerMode>,
    registry: &Registry,
    infos: Vec<SessionInfo>,
    only: Option<SessionId>,
) -> Option<serde_json::Value> {
    let mut consoles = Vec::new();
    for mut info in infos
        .into_iter()
        .filter(|i| only.is_none_or(|id| id == i.id))
    {
        registry.resync(info.id);
        registry.sample_once(info.id);
        info.processes = registry.summary(info.id);
        let mut console = serde_json::to_value(&info).ok()?;
        if only.is_some() {
            let rows = serde_json::to_value(registry.rows(info.id)).ok()?;
            console.as_object_mut()?.insert("rows".to_owned(), rows);
        }
        consoles.push(console);
    }
    if only.is_some() && consoles.is_empty() {
        return None;
    }
    Some(serde_json::json!({
        "mode": mode.map(ContainerMode::as_wire),
        "consoles": consoles,
    }))
}

async fn consoles_route(sessions: Arc<SessionManager>, query: ConsolesQuery) -> Response {
    let body = super::blocking_read(move || {
        consoles_body(
            sessions.container_mode(),
            sessions.registry(),
            sessions.list(),
            query.id,
        )
    })
    .await;
    match body {
        Some(Some(body)) => Json(body).into_response(),
        Some(None) => super::session_target::unknown_session().into_response(),
        None => axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// `/api/consoles`.
pub(crate) fn console_routes(s: &RouterShared) -> Router {
    Router::new().route(
        "/api/consoles",
        get({
            let sessions = Arc::clone(&s.sessions);
            move |Query(query): Query<ConsolesQuery>| consoles_route(Arc::clone(&sessions), query)
        }),
    )
}

#[cfg(test)]
mod tests {
    use std::io;

    use ralphy_proc_util::container::ProcessFacts;

    use super::*;
    use crate::process_registry::Members;

    /// A container whose members are processes 10 and 11.
    struct Two;

    impl Members for Two {
        fn members(&self) -> io::Result<Vec<u32>> {
            Ok(vec![10, 11])
        }

        fn facts(&self, pids: &[u32]) -> Vec<ProcessFacts> {
            pids.iter()
                .map(|&pid| {
                    let mut facts = ProcessFacts::unknown(pid);
                    facts.created = Some(1_000 + u64::from(pid));
                    facts
                })
                .collect()
        }
    }

    fn info(id: SessionId) -> SessionInfo {
        SessionInfo {
            id,
            repo: "owner/repo".to_owned(),
            agent: "claude".to_owned(),
            kind: "agent".to_owned(),
            started_at: 1,
            environment: None,
            name: None,
            checkout: None,
            record: None,
            ephemeral: false,
            agent_state: None,
            processes: None,
            deactivation: None,
            automatic_sleep: None,
        }
    }

    fn registry_of(ids: &[SessionId]) -> Registry {
        let registry = Registry::default();
        for &id in ids {
            registry.register(id, ContainerMode::Job, Arc::new(Two));
        }
        registry
    }

    #[test]
    fn api_consoles_lists_the_mode_and_each_console() {
        let registry = registry_of(&[1, 2]);
        let infos = vec![info(1), info(2)];
        let body = consoles_body(Some(ContainerMode::Job), &registry, infos, None)
            .expect("the list has no unknown console");
        assert_eq!(body["mode"], "job", "{body}");
        let consoles = body["consoles"].as_array().expect("a list of consoles");
        let ids: Vec<_> = consoles.iter().map(|c| c["id"].clone()).collect();
        assert_eq!(ids, [1, 2], "{body}");
        for console in consoles {
            assert_eq!(console["processes"]["count"], 2, "{console}");
            assert!(console.get("rows").is_none(), "{console}");
        }
    }

    #[test]
    fn api_consoles_gives_the_rows_of_one_console() {
        let registry = registry_of(&[1, 2]);
        let infos = vec![info(1), info(2)];
        let body = consoles_body(Some(ContainerMode::Job), &registry, infos, Some(2))
            .expect("console 2 is hosted");
        let consoles = body["consoles"].as_array().expect("a list of consoles");
        assert_eq!(consoles.len(), 1, "{body}");
        assert_eq!(consoles[0]["id"], 2, "{body}");
        let rows = consoles[0]["rows"].as_array().expect("the rows");
        let kinds: Vec<_> = rows.iter().map(|r| r["kind"].clone()).collect();
        assert_eq!(kinds, ["agent", "work"], "{body}");
        assert_eq!(rows[0]["pid"], 10, "{body}");
        let none = consoles_body(None, &registry, vec![info(1)], Some(9));
        assert!(none.is_none(), "an unknown console has no body");
        let volatile = [
            "/consoles/0/processes/last_activity",
            "/consoles/0/processes/read_at",
            "/consoles/0/rows/0/entered_at",
            "/consoles/0/rows/1/entered_at",
        ];
        crate::tests::golden::check("api-consoles", body, &volatile);
    }
}
