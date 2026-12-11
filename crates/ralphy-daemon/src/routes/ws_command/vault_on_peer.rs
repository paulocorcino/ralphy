//! The vault verbs for a checkout of a peer: this daemon relays each one to the peer for the
//! operator, with the relay grant it keeps (ADR-0092 D3a, D10a, D10d). The grant never
//! reaches the browser.

use std::time::Instant;

use ralphy_wording::FailureSet;
use serde_json::Value;

use super::vault_verbs::vault_failure;
use super::{for_peer, relay_to_peer};
use crate::peer::PeerDescriptor;
use crate::protocol::Command;
use crate::vault::{PeerCheckout, VaultCaller, GRANT_FIELD, GRANT_HEADER, KEPT};
use crate::{dispatch, DaemonFailure};

/// The peer's reply to the vault verb `cmd` for its repo `slug`, as the browser may see it.
pub(super) async fn relay(peer: &PeerDescriptor, cmd: &Command, slug: &str) -> Value {
    let at = checkout_of(peer, slug, cmd);
    let grant = KEPT.token(&at, Instant::now());
    let headers: Vec<(&str, &str)> = grant.iter().map(|g| (GRANT_HEADER, g.as_str())).collect();
    let mut reply = relay_to_peer(peer, &for_peer(cmd, slug), &headers).await;
    keep_grant(at, &mut reply);
    if is_older_peer(&reply) {
        return vault_failure(DaemonFailure::VaultPeerOlder, &[("env", &peer.environment)]);
    }
    reply
}

/// The grant to send with a registry verb relayed to `peer`: only for a `dir.list` of the
/// operator, for the project of `peer` whose `repo` and `checkout` the payload names (D10c).
/// The `repo` becomes the peer's own name of it; a `repo` of another daemon is dropped.
pub(super) fn dir_list_grant(
    caller: VaultCaller,
    verb: dispatch::Verb,
    peer: &PeerDescriptor,
    proxied: &mut Command,
) -> Option<String> {
    if caller != VaultCaller::Operator || verb != dispatch::Verb::DirList {
        return None;
    }
    let fields = proxied.payload.as_object_mut()?;
    let repo = fields.remove("repo")?;
    let prefix = format!("{}/", peer.daemon_id);
    let slug = repo.as_str()?.strip_prefix(&prefix)?.to_owned();
    fields.insert("repo".into(), Value::String(slug.clone()));
    KEPT.token(&checkout_of(peer, &slug, proxied), Instant::now())
}

fn checkout_of(peer: &PeerDescriptor, slug: &str, cmd: &Command) -> PeerCheckout {
    let checkout = cmd.payload.get("checkout").and_then(Value::as_str);
    PeerCheckout {
        peer: peer.daemon_id.clone(),
        slug: slug.to_owned(),
        checkout: checkout.unwrap_or("").to_owned(),
    }
}

/// Keeps the grant a reply carries and takes it out, or lets go of the kept grant when the
/// peer asks for the password again.
fn keep_grant(at: PeerCheckout, reply: &mut Value) {
    let Some(fields) = reply.as_object_mut() else {
        return;
    };
    if let Some(Value::String(grant)) = fields.remove(GRANT_FIELD) {
        KEPT.keep(at, grant, Instant::now());
    } else if failure_code(fields) == Some(DaemonFailure::VaultPasswordAgain.code()) {
        KEPT.forget(&at);
    }
}

/// Whether the peer is a Ralphy that does not run a relayed vault verb: it refused every
/// vault verb of a peer, or it has no vault verbs.
fn is_older_peer(reply: &Value) -> bool {
    let Some(fields) = reply.as_object() else {
        return false;
    };
    let refused = failure_code(fields) == Some(DaemonFailure::VaultOnAPeer.code());
    let unknown = fields.get("status").and_then(Value::as_str) == Some("error")
        && fields.get("message").and_then(Value::as_str) == Some("unknown verb");
    refused || unknown
}

fn failure_code(fields: &serde_json::Map<String, Value>) -> Option<&str> {
    fields.get("failure")?.get("code")?.as_str()
}
