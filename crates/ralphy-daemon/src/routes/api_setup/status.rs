//! `GET /api/setup/status`, `POST /api/setup/open` and `POST /api/setup/dismiss`:
//! the setup routes a page reaches with no setup cookie. They are behind the
//! bind policy, as every other route, and need no setup cookie because they
//! hold no code. The dismiss ends the setup the way `finish` does.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use super::{failed, off_runtime, state_reply, with_setup_cookie, SetupShared};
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

/// Give a setup cookie with no code (ADR-0102 D6, amendment of 2026-12-17). A
/// page the bind policy admits has the whole ADE and could already set the
/// factors or dismiss the setup, so the code adds nothing for it. The setup
/// gate skips the bind policy, so there only the code opens the setup.
fn open_route(s: &SetupShared, headers: &HeaderMap) -> Response {
    let store = match s.pending_store() {
        Ok(store) => store,
        Err(refused) => return *refused,
    };
    if crate::routes::guard::setup_gate::holds(&s.auth, store) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    tracing::info!("the first-run setup was opened by a page the bind policy admits");
    with_setup_cookie(s, headers, store)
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
            "/api/setup/open",
            post(|State(s): State<SetupShared>, headers: HeaderMap| {
                off_runtime(move || open_route(&s, &headers))
            }),
        )
        .route(
            "/api/setup/dismiss",
            post(|State(s): State<SetupShared>| off_runtime(move || dismiss_route(&s))),
        )
        .with_state(shared.clone())
}
