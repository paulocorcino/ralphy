//! `POST /api/command`: a one-reply command over HTTP (ADR-0082 D1). The body
//! is the `Command` the command socket takes, and the answer is the one reply
//! payload the socket would send. A verb whose output streams is refused
//! here: the workbench sends it on the command socket. Same guard, body cap
//! and audit record as the socket (ADR-0072 D3, D11).

use axum::extract::DefaultBodyLimit;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Extension, Json, Router};

use super::audit_layer::{Caller, SocketAudit};
use super::RouterShared;
use super::{answer_one, host_refusal, request_may_carry_a_secret, Answer, CommandCtx};
use crate::protocol::Command;

/// The answer to a verb whose output streams.
fn streams_refusal() -> serde_json::Value {
    serde_json::json!({
        "status": "error",
        "message": "This command sends its output while it runs, so the ADE sends it \
        on the command socket.",
    })
}

/// The one reply to `cmd`, or the refusal of a verb that streams. A host
/// verb that its own checks refuse gets that refusal, as on the socket.
async fn reply(ctx: &CommandCtx, cmd: &Command, who: &SocketAudit) -> serde_json::Value {
    match answer_one(ctx, cmd, who).await {
        Answer::Reply(reply) => reply,
        Answer::Stream(verb) if verb.is_host() => {
            host_refusal(cmd, verb, ctx.secret_ok).unwrap_or_else(streams_refusal)
        }
        Answer::Stream(_) => streams_refusal(),
    }
}

pub(crate) fn command_http_routes(s: &RouterShared) -> Router {
    let registry_path = s.registry_path.clone();
    let peers_dir = s.peers_dir.clone();
    let daemon_id = s.daemon_id.clone();
    let sessions = std::sync::Arc::clone(&s.sessions);
    let containers = std::sync::Arc::clone(&s.containers);
    let audit = std::sync::Arc::clone(&s.audit);
    let bound_port = s.bound_port;
    let cloud_storage = s.cloud_storage.clone();
    let cloud_now = s.cloud_now.clone();
    let host_updates = std::sync::Arc::clone(&s.host_updates);
    Router::new()
        .route(
            "/api/command",
            post(
                move |headers: HeaderMap,
                      caller: Option<Extension<Caller>>,
                      Json(cmd): Json<Command>| {
                    let ctx = CommandCtx {
                        registry_path: registry_path.clone(),
                        peers_dir: peers_dir.clone(),
                        daemon_id: daemon_id.clone(),
                        sessions: std::sync::Arc::clone(&sessions),
                        containers: std::sync::Arc::clone(&containers),
                        secret_ok: request_may_carry_a_secret(&headers),
                        bound_port,
                        cloud_storage: cloud_storage.clone(),
                        cloud_now: cloud_now.clone(),
                        host_updates: std::sync::Arc::clone(&host_updates),
                    };
                    let who = SocketAudit::of(std::sync::Arc::clone(&audit), caller);
                    async move { Json(reply(&ctx, &cmd, &who).await) }
                },
            ),
        )
        .layer(DefaultBodyLimit::max(crate::tree::MAX_COMMAND_BYTES))
}

#[cfg(test)]
mod tests {
    use crate::protocol::Command;

    /// The body the page sends (`ui-tests/fixtures/api-command--request.json`):
    /// the route reads it as the `Command` the command socket takes.
    #[test]
    fn the_shared_request_body_is_a_command() {
        let body = include_str!("../../ui-tests/fixtures/api-command--request.json");
        let cmd: Command =
            serde_json::from_str(body).expect("the shared request body is a command");
        assert_eq!(cmd.verb, "tree.list");
    }
}
