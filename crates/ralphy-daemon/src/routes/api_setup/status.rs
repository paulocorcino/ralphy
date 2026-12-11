//! `GET /api/setup/status` and `POST /api/setup/dismiss`: the two setup routes
//! a page reaches with no setup cookie. Both are behind the bind policy, as
//! every other route, and need no setup cookie because they hold no code.
//! The dismiss ends the setup the way `finish` does.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use super::{failed, off_runtime, state_reply, SetupShared};
use crate::routes::{push, Push};
use crate::setup::{self, SetupState, Step, StepOutcome};

#[derive(serde::Serialize)]
struct Status {
    pending: bool,
    next_step: Option<Step>,
    this_page_has_setup: bool,
}

/// The first step the owner has not done or skipped.
fn next_step(state: SetupState) -> Option<Step> {
    let steps = state.steps;
    [
        (Step::Name, steps.name),
        (Step::Security, steps.security),
        (Step::Project, steps.project),
        (Step::Agent, steps.agent),
    ]
    .into_iter()
    .find(|(_, outcome)| *outcome == StepOutcome::Open)
    .map(|(step, _)| step)
}

fn status_route(s: &SetupShared, headers: &HeaderMap) -> Response {
    let Some(store) = s.store.as_deref() else {
        return Json(Status {
            pending: false,
            next_step: None,
            this_page_has_setup: false,
        })
        .into_response();
    };
    match setup::read_state(store) {
        Ok(state) => {
            let pending = !state.is_done();
            Json(Status {
                pending,
                next_step: next_step(state).filter(|_| pending),
                this_page_has_setup: pending && s.cookie_valid(headers),
            })
            .into_response()
        }
        Err(e) => failed(&e, "the setup state could not be read"),
    }
}

/// End the pending setup: 200 with the done state, or 409 when it is already done.
fn dismiss_route(s: &SetupShared) -> Response {
    let store = match s.pending_store() {
        Ok(store) => store,
        Err(refused) => return *refused,
    };
    if let Err(e) = setup::finish(store) {
        return failed(&e, "the setup could not be finished");
    }
    tracing::info!("the first-run setup was dismissed");
    push(&s.pushes, Push::Setup);
    state_reply(store)
}

pub(super) fn routes(shared: &SetupShared) -> Router {
    Router::new()
        .route(
            "/api/setup/status",
            get(|State(s): State<SetupShared>, headers: HeaderMap| {
                off_runtime(move || status_route(&s, &headers))
            }),
        )
        .route(
            "/api/setup/dismiss",
            post(|State(s): State<SetupShared>| off_runtime(move || dismiss_route(&s))),
        )
        .with_state(shared.clone())
}
