//! The vault verbs for a checkout of a peer: this daemon relays each one to the peer for the
//! operator, with the relay grant it keeps (ADR-0092 D3a, D10a, D10d). The grant never
//! reaches the browser.

use ralphy_wording::FailureSet;
use serde_json::Value;

use super::vault_verbs::vault_failure;
use super::{for_peer, relay_to_peer};
use crate::peer::PeerDescriptor;
use crate::protocol::Command;
use crate::vault::{Kept, PeerCheckout, VaultCaller, GRANT_FIELD, GRANT_HEADER};
use crate::{dispatch, DaemonFailure};

/// The peer's reply to the vault verb `cmd` for its repo `slug`, as the browser may see it.
/// `kept` holds the grants this daemon keeps.
pub(super) async fn relay(kept: &Kept, peer: &PeerDescriptor, cmd: &Command, slug: &str) -> Value {
    let at = checkout_of(peer, slug, cmd);
    let grant = kept_token(kept, &at);
    let headers: Vec<(&str, &str)> = grant.iter().map(|g| (GRANT_HEADER, g.as_str())).collect();
    let mut reply = relay_to_peer(peer, &for_peer(cmd, slug), &headers).await;
    keep_grant(kept, at, &mut reply);
    if is_older_peer(&reply) {
        return vault_failure(DaemonFailure::VaultPeerOlder, &[("env", &peer.environment)]);
    }
    reply
}

/// The grant to send with a registry verb relayed to `peer`: only for a `dir.list` of the
/// operator, for the project of `peer` whose `repo` and `checkout` the payload names (D10c).
/// The `repo` becomes the peer's own name of it; a `repo` of another daemon is dropped.
pub(super) fn dir_list_grant(
    kept: &Kept,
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
    kept_token(kept, &checkout_of(peer, &slug, proxied))
}

/// Lets go of the grants kept for a peer the operator removed: one not in `peers`.
pub(super) fn forget_removed_peers(kept: &Kept, peers: &[PeerDescriptor]) {
    let ids: Vec<&str> = peers.iter().map(|p| p.daemon_id.as_str()).collect();
    if let Err(e) = kept.forget_other_peers(&ids) {
        tracing::warn!(
            error = format!("{e:#}"),
            "the relay grants of a removed peer stay"
        );
    }
}

/// The grant kept for `at`; none when the kept grants cannot be read.
fn kept_token(kept: &Kept, at: &PeerCheckout) -> Option<String> {
    kept.token(at).unwrap_or_else(|e| {
        tracing::warn!(
            error = format!("{e:#}"),
            "the kept relay grants are unreadable"
        );
        None
    })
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
fn keep_grant(kept: &Kept, at: PeerCheckout, reply: &mut Value) {
    let Some(fields) = reply.as_object_mut() else {
        return;
    };
    let changed = if let Some(Value::String(grant)) = fields.remove(GRANT_FIELD) {
        kept.keep(at, grant)
    } else if failure_code(fields) == Some(DaemonFailure::VaultPasswordAgain.code()) {
        kept.forget(&at)
    } else {
        Ok(())
    };
    if let Err(e) = changed {
        tracing::warn!(
            error = format!("{e:#}"),
            "the kept relay grants did not change"
        );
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
