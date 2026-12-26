//! The first-run setup routes (ADR-0102 D5, D9, D12). `POST /api/setup/code`
//! trades the setup code for a setup cookie, under the login throttle, and
//! `POST /api/setup/open` gives one with no code off the setup gate; the
//! other routes take only that cookie. The bind policy runs first, in the
//! guard. Every route reads the store beside `repos.toml` on each request and
//! answers 409 once the setup is done. No handler reads a query string or a
//! path parameter: the code is a secret and rides in a form body only.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::rejection::FormRejection;
use axum::extract::Form;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use super::{blocking_read, now_unix, push, request_is_https, Push, RouterShared};
use crate::wording::{failure_reply, DaemonFailure};
use crate::{auth, identity, setup};

mod cookie;
mod status;

pub(crate) use cookie::SetupKey;

/// A refused request: its answer.
type Refusal = Box<Response>;

/// What the setup routes share.
#[derive(Clone)]
struct SetupShared {
    /// The daemon store; `None` for a router with no store, which has no setup.
    store: Option<PathBuf>,
    auth: Arc<auth::AuthState>,
    identity: identity::LiveIdentity,
    daemon_id: Option<String>,
    key: SetupKey,
    pushes: tokio::sync::broadcast::Sender<Push>,
}

impl SetupShared {
    fn daemon_id(&self) -> &str {
        self.daemon_id.as_deref().unwrap_or_default()
    }

    fn cookie_name(&self) -> String {
        cookie::name(self.daemon_id.as_deref())
    }

    /// The store, while its setup is pending.
    fn pending_store(&self) -> Result<&Path, Refusal> {
        let Some(store) = self.store.as_deref() else {
            return Err(Box::new(setup_done()));
        };
        match setup::read_state(store) {
            Ok(state) if state.is_done() => Err(Box::new(setup_done())),
            Ok(_) => Ok(store),
            Err(e) => Err(Box::new(failed(&e, "the setup state could not be read"))),
        }
    }

    /// The store of a pending setup, for a request with a valid setup cookie.
    fn admit(&self, headers: &HeaderMap) -> Result<&Path, Refusal> {
        if !self.cookie_valid(headers) {
            return Err(Box::new(StatusCode::UNAUTHORIZED.into_response()));
        }
        self.pending_store()
    }

    fn cookie_valid(&self, headers: &HeaderMap) -> bool {
        let cookies = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
        self.key.admits(
            self.daemon_id.as_deref(),
            self.auth.epoch().get(),
            cookies,
            now_unix(),
        )
    }
}

/// The daemon store beside `registry_path`, which holds the setup files.
pub(crate) fn setup_store(registry_path: &Path) -> Option<PathBuf> {
    registry_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

fn setup_done() -> Response {
    StatusCode::CONFLICT.into_response()
}

/// Log `e` and answer 500 with `what`. A setup error names files, never the code.
fn failed(e: &anyhow::Error, what: &'static str) -> Response {
    tracing::warn!(error = %format!("{e:#}"), "{what}");
    (StatusCode::INTERNAL_SERVER_ERROR, what).into_response()
}

/// The setup state of `store` as JSON.
fn state_reply(store: &Path) -> Response {
    match setup::read_state(store) {
        Ok(state) => Json(state).into_response(),
        Err(e) => failed(&e, "the setup state could not be read"),
    }
}

fn with_cookie(mut resp: Response, set_cookie: &str) -> Response {
    if let Ok(v) = HeaderValue::from_str(set_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
    resp
}

/// The `POST /api/setup/code` form.
#[derive(serde::Deserialize)]
struct CodeForm {
    code: String,
}

/// `POST /api/setup/code`: 200 with the state and a setup cookie for the
/// right code, 401 for a wrong one, 429 while the login throttle is locked.
fn trade_code(s: &SetupShared, headers: &HeaderMap, form: &CodeForm) -> Response {
    let store = match s.pending_store() {
        Ok(store) => store,
        Err(refused) => return *refused,
    };
    if let Err(retry_after) = s.auth.throttle_check() {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, retry_after.to_string())],
            "too many attempts, try again shortly",
        )
            .into_response();
    }
    match setup::code_matches(store, &form.code) {
        Ok(true) => s.auth.throttle_record(true),
        Ok(false) => {
            s.auth.throttle_record(false);
            return StatusCode::UNAUTHORIZED.into_response();
        }
        Err(e) => return failed(&e, "the setup code could not be read"),
    }
    tracing::info!("the first-run setup was opened with its setup code");
    with_setup_cookie(s, headers, store)
}

/// The setup state of `store`, with a new setup cookie.
fn with_setup_cookie(s: &SetupShared, headers: &HeaderMap, store: &Path) -> Response {
    let value = s.key.sign(s.daemon_id(), s.auth.epoch().get(), now_unix());
    let secure = request_is_https(headers);
    with_cookie(
        state_reply(store),
        &cookie::set_cookie_value(&s.cookie_name(), &value, secure),
    )
}

/// `GET /api/setup`: the setup state, and whether the setup gate holds.
fn state_route(s: &SetupShared, headers: &HeaderMap) -> Response {
    let store = match s.admit(headers) {
        Ok(store) => store,
        Err(refused) => return *refused,
    };
    let state = match setup::read_state(store) {
        Ok(state) => state,
        Err(e) => return failed(&e, "the setup state could not be read"),
    };
    let mut reply = serde_json::json!(state);
    if let Some(fields) = reply.as_object_mut() {
        let gate = super::guard::setup_gate::holds(&s.auth, store);
        fields.insert("gate".to_owned(), serde_json::Value::Bool(gate));
    }
    Json(reply).into_response()
}

/// The `POST /api/setup/identity` form: `avatar` is an index in `AVATARS`.
#[derive(serde::Deserialize)]
struct IdentityForm {
    name: String,
    avatar: usize,
}

/// `POST /api/setup/identity`: rename the daemon, keeping its id; 400 with the
/// reason for a name or avatar that is refused.
fn identity_route(s: &SetupShared, _store: &Path, form: &IdentityForm) -> Response {
    let name = match identity::validate_name(&form.name) {
        Ok(name) => name,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    let Some(avatar) = identity::AVATARS.get(form.avatar) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match s.identity.rename(name, (*avatar).to_owned()) {
        Ok(renamed) => Json(serde_json::json!({
            "name": renamed.name,
            "avatar": renamed.avatar,
        }))
        .into_response(),
        Err(e) => failed(&e, "the daemon could not be renamed"),
    }
}

/// The `POST /api/setup/step` form.
#[derive(serde::Deserialize)]
struct StepForm {
    step: setup::Step,
    outcome: setup::StepOutcome,
}

/// `POST /api/setup/step`: record what the operator did with one step.
fn step_route(_s: &SetupShared, store: &Path, form: &StepForm) -> Response {
    match setup::mark_step(store, form.step, form.outcome) {
        Ok(()) => state_reply(store),
        Err(e) => failed(&e, "the setup step could not be saved"),
    }
}

/// `POST /api/setup/finish`: mark the setup done, delete the code and clear
/// the setup cookie.
fn finish_route(s: &SetupShared, headers: &HeaderMap) -> Response {
    let store = match s.admit(headers) {
        Ok(store) => store,
        Err(refused) => return *refused,
    };
    if super::guard::setup_gate::holds(&s.auth, store) {
        // Done now, the daemon would have a required login that nobody can pass.
        let failure = DaemonFailure::SetupNeedsAuthenticator.failure(&[]);
        return (StatusCode::CONFLICT, Json(failure_reply(&failure))).into_response();
    }
    if let Err(e) = setup::finish(store) {
        return failed(&e, "the setup could not be finished");
    }
    tracing::info!("the first-run setup is done");
    push(&s.pushes, Push::Setup);
    let clear = crate::cookie::clear_cookie_value_with(&s.cookie_name(), request_is_https(headers));
    with_cookie(state_reply(store), &clear)
}

/// Run a handler on the blocking pool: each one reads and writes store files.
async fn off_runtime(handler: impl FnOnce() -> Response + Send + 'static) -> Response {
    blocking_read(handler).await.unwrap_or_else(|| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "the setup request did not finish",
        )
            .into_response()
    })
}

/// A form handler: the cookie is checked before the form, so a request with
/// no setup cookie is a 401 whatever its body.
fn with_form<T: Send + 'static>(
    s: &SetupShared,
    headers: HeaderMap,
    form: Result<Form<T>, FormRejection>,
    handler: fn(&SetupShared, &Path, &T) -> Response,
) -> impl std::future::Future<Output = Response> {
    let s = s.clone();
    off_runtime(move || {
        let store = match s.admit(&headers) {
            Ok(store) => store,
            Err(refused) => return *refused,
        };
        match form {
            Ok(Form(form)) => handler(&s, store, &form),
            Err(rejection) => rejection.into_response(),
        }
    })
}

/// The setup routes, signing their cookies with `key`.
pub(crate) fn setup_routes(s: &RouterShared, key: SetupKey) -> Router {
    let shared = SetupShared {
        store: setup_store(&s.registry_path),
        auth: Arc::clone(&s.auth),
        identity: s.identity.clone(),
        daemon_id: s.daemon_id.clone(),
        key,
        pushes: s.pushes.clone(),
    };
    let code = shared.clone();
    let state = shared.clone();
    let rename = shared.clone();
    let step = shared.clone();
    Router::new()
        .merge(status::routes(&shared))
        .route(
            "/api/setup/code",
            post(move |headers: HeaderMap, Form(form): Form<CodeForm>| {
                let s = code.clone();
                off_runtime(move || trade_code(&s, &headers, &form))
            }),
        )
        .route(
            "/api/setup",
            get(move |headers: HeaderMap| {
                let s = state.clone();
                off_runtime(move || state_route(&s, &headers))
            }),
        )
        .route(
            "/api/setup/identity",
            post(move |headers, form| with_form(&rename, headers, form, identity_route)),
        )
        .route(
            "/api/setup/step",
            post(move |headers, form| with_form(&step, headers, form, step_route)),
        )
        .route(
            "/api/setup/finish",
            post(move |headers: HeaderMap| {
                let s = shared.clone();
                off_runtime(move || finish_route(&s, &headers))
            }),
        )
}
