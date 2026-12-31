//! The answer to every request while the login secrets do not open (ADR-0109, amendment of
//! 2026-12-31).

use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};

/// How soon a client asks again, in seconds. The daemon asks Windows at most as often.
const ASK_AGAIN: &str = "30";

const PAGE: &str = "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
    <meta name=\"viewport\" content=\"width=device-width\">\n\
    <meta http-equiv=\"refresh\" content=\"30\">\n<title>Ralphy</title>\n\
    <h1>Ralphy cannot open its secrets yet</h1>\n\
    <p>Nobody can sign in until they open. Ralphy tries again by itself.</p>\n\
    <p>To see the reason, run <code>ralphy doctor</code> on this computer.</p>\n</html>\n";

/// `503`, not `401`: another daemon must not read it as a refused token.
pub(super) fn refusal() -> Response {
    let headers = [(header::RETRY_AFTER, ASK_AGAIN)];
    (StatusCode::SERVICE_UNAVAILABLE, headers, Html(PAGE)).into_response()
}
