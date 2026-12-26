//! `file.preview`: the token that opens the files of a checkout as pages.

use std::path::Path;

use super::checkout_of;
use crate::peer::PeerDescriptor;
use crate::protocol::Command;

/// `file.preview` (ADR-0089 D3): with `revoke`, end that token; else make a
/// token for the files of the repo, or of the checkout the payload names.
pub(super) async fn here(cmd: &Command, repo_path: &Path) -> serde_json::Value {
    if let Some(reply) = revoked(cmd) {
        return reply;
    }
    let checkout = match checkout_of(cmd, repo_path).await {
        Ok(checkout) => checkout,
        Err(reply) => return reply,
    };
    let root = checkout.map_or_else(|| repo_path.to_path_buf(), |c| c.root().to_path_buf());
    let token = crate::preview::PREVIEWS.open(root, std::time::Instant::now());
    serde_json::json!({ "status": "ok", "token": token })
}

/// With `revoke`, end that token and answer; else `None`.
fn revoked(cmd: &Command) -> Option<serde_json::Value> {
    let token = cmd.payload.get("revoke").and_then(|v| v.as_str())?;
    crate::preview::PREVIEWS.close(token);
    Some(serde_json::json!({ "status": "ok" }))
}

/// `file.preview` for a repo of `peer`: the token lives on this daemon.
pub(super) fn on_peer(cmd: &Command, peer: &PeerDescriptor, slug: &str) -> serde_json::Value {
    if let Some(reply) = revoked(cmd) {
        return reply;
    }
    let checkout = cmd.payload.get("checkout").and_then(|v| v.as_str());
    let scope = crate::preview::Scope::Peer {
        peer: Box::new(peer.clone()),
        slug: slug.to_owned(),
        checkout: checkout.filter(|name| !name.is_empty()).map(str::to_owned),
    };
    let token = crate::preview::PREVIEWS.open(scope, std::time::Instant::now());
    serde_json::json!({ "status": "ok", "token": token })
}
