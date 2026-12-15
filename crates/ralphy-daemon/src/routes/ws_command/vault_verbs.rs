//! The vault verbs on the command socket and `POST /api/command` (ADR-0092 D3, D10). The
//! access rule runs first, then the verb runs on a checkout of this daemon, or is relayed for
//! the operator to the peer that holds the checkout (D3a).

use super::{repo_ref, store_dir, unknown_daemon, CommandCtx};
use crate::peer::read_peer_store;
use crate::protocol::Command;
use crate::routes::audit_layer::SocketAudit;
use crate::routes::blocking_read;
use crate::wording::failure_reply;
use crate::{dispatch, fleet, vault, DaemonFailure};

/// The one reply to `verb` when it is a vault verb, else `None`.
pub(super) async fn answer(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: dispatch::Verb,
    who: &SocketAudit,
) -> Option<serde_json::Value> {
    let verb = vault::VaultVerb::of_command(verb, &cmd.payload)?;
    Some(reply(ctx, cmd, verb, who).await)
}

async fn reply(
    ctx: &CommandCtx,
    cmd: &Command,
    verb: vault::VaultVerb,
    who: &SocketAudit,
) -> serde_json::Value {
    let caller = vault::VaultCaller::of(who.actor);
    if let Some(failure) = vault::refusal(verb, caller, ctx.secret_ok) {
        return vault_failure(failure, &[]);
    }
    if caller == vault::VaultCaller::Bearer {
        return cli_reply(ctx, cmd, verb).await;
    }
    let (descriptors, _) = read_peer_store(ctx.peers_dir.clone()).await;
    let local_id = ctx.daemon_id.as_deref().unwrap_or("");
    let slug = match fleet::route(repo_ref(cmd), local_id, &descriptors) {
        fleet::Route::Local { slug } => slug.to_owned(),
        fleet::Route::UnknownDaemon { daemon_id } => return unknown_daemon(daemon_id),
        fleet::Route::Peer { peer, slug } => {
            if verb == vault::VaultVerb::CloudSend {
                send_now_for_peer(ctx, &peer.daemon_id, slug, cmd).await;
            }
            let kept = vault::Kept::in_store(&store_dir(&ctx.peers_dir));
            super::vault_on_peer::forget_removed_peers(&kept, &descriptors);
            return super::vault_on_peer::relay(&kept, peer, cmd, slug).await;
        }
    };
    let registry_path = ctx.registry_path.clone();
    let store = store_dir(&ctx.peers_dir);
    let payload = cmd.payload.clone();
    let storage = ctx.cloud_storage.clone();
    // scrypt takes about a second: the verb runs off the runtime.
    blocking_read(
        move || match vault::checkout_root(&registry_path, &slug, &payload) {
            Ok(root) => vault::run_with_cloud(verb, &root, &store, &payload, storage.as_deref()),
            Err(e) => vault_failure(
                DaemonFailure::VaultCheckoutNotFound,
                &[("cause", &e.to_string())],
            ),
        },
    )
    .await
    .unwrap_or_else(|| vault_failure(DaemonFailure::VaultUnavailable, &[]))
}

/// Sends the vault of a peer checkout now when this daemon sends for that peer. The relay
/// that follows reads the state the send left; a peer with its own connection sends there.
async fn send_now_for_peer(ctx: &CommandCtx, peer: &str, slug: &str, cmd: &Command) {
    let checkout = cmd
        .payload
        .get("checkout")
        .and_then(serde_json::Value::as_str);
    let sent = ctx.cloud_now.send(peer, slug, checkout).await;
    tracing::debug!(peer, repo = slug, sent, "a cloud send asked for now");
}

/// The reply to a verb of the CLI: on the checkout that holds the payload's `cwd`, never the
/// `repo` it names (ADR-0092 D12).
async fn cli_reply(ctx: &CommandCtx, cmd: &Command, verb: vault::VaultVerb) -> serde_json::Value {
    let registry_path = ctx.registry_path.clone();
    let store = store_dir(&ctx.peers_dir);
    let payload = cmd.payload.clone();
    blocking_read(move || vault::run_for_the_cli(verb, &registry_path, &store, &payload))
        .await
        .unwrap_or_else(|| vault_failure(DaemonFailure::VaultUnavailable, &[]))
}

pub(super) fn vault_failure(failure: DaemonFailure, details: &[(&str, &str)]) -> serde_json::Value {
    failure_reply(&failure.failure(details))
}
