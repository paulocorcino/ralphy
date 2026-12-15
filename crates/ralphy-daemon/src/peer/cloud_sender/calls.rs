//! The calls of the cloud sender to a peer: its vault list, the bytes of one vault, and the
//! result of a send.

use std::sync::Arc;

use serde::Serialize;

use super::claim::{self, Claimed};
use super::{CloudSender, VaultKey};
use crate::peer::{self, PeerDescriptor};
use crate::routes::encode_query_value;
use crate::vault::{self, PeerVault, SendResult, VaultBytes, VaultList};

const VAULTS_PATH: &str = "/api/cloud-storage/main/vaults";
const VAULT_PATH: &str = "/api/cloud-storage/main/vault";
const RESULT_PATH: &str = "/api/cloud-storage/main/result";

/// The vault list of `peer`, or `None` when it did not give one.
pub(super) async fn read_list(peer: &PeerDescriptor) -> Option<VaultList> {
    match peer::client::get(peer, VAULTS_PATH).await {
        Ok((200, body)) => match serde_json::from_slice(&body) {
            Ok(list) => Some(list),
            Err(e) => {
                let id = &peer.daemon_id;
                tracing::debug!(daemon_id = %id, error = %e, "a vault list is unreadable");
                None
            }
        },
        Ok((status, _)) => {
            tracing::debug!(daemon_id = %peer.daemon_id, status, "the peer gave no vault list");
            None
        }
        Err(e) => {
            let error = format!("{e:#}");
            tracing::debug!(daemon_id = %peer.daemon_id, %error, "the peer gave no vault list");
            None
        }
    }
}

/// The bytes of the vault `key` of `peer`, asked by the main daemon `main`.
async fn read_bytes(peer: &PeerDescriptor, key: &VaultKey, main: &str) -> Option<VaultBytes> {
    let checkout = key.checkout.as_deref().map_or_else(String::new, |c| {
        format!("&checkout={}", encode_query_value(c))
    });
    let (repo, main) = (encode_query_value(&key.repo), encode_query_value(main));
    let path = format!("{VAULT_PATH}?repo={repo}&main={main}{checkout}");
    match peer::client::get_vault(peer, &path).await {
        Ok((200, body)) => match serde_json::from_slice(&body) {
            Ok(given) => Some(given),
            Err(e) => {
                let id = &peer.daemon_id;
                tracing::warn!(daemon_id = %id, error = %e, "the vault bytes are unreadable");
                None
            }
        },
        Ok((status, _)) => {
            tracing::debug!(daemon_id = %peer.daemon_id, status, "the peer gave no vault bytes");
            None
        }
        Err(e) => {
            let error = format!("{e:#}");
            tracing::warn!(daemon_id = %peer.daemon_id, %error, "the vault bytes were not read");
            None
        }
    }
}

/// The body of `POST /api/cloud-storage/main/result`.
#[derive(Serialize)]
struct ResultPost<'a> {
    main: &'a str,
    repo: &'a str,
    checkout: Option<&'a str>,
    #[serde(flatten)]
    result: &'a SendResult,
}

/// Send the vault `key` of `peer` and post the result to the peer. The answer is the hash of
/// the bytes it sent, or `None` when nothing was sent.
pub(super) async fn send_one(
    sender: &CloudSender,
    peer: &PeerDescriptor,
    key: &VaultKey,
) -> Option<String> {
    let list = read_list(peer).await?;
    let listed = list
        .vaults
        .into_iter()
        .find(|v| v.repo == key.repo && v.checkout == key.checkout)?;
    let given = read_bytes(peer, key, &sender.daemon_id).await?;
    let (storage, host) = (Arc::clone(&sender.storage), list.host);
    let sent = tokio::task::spawn_blocking(move || {
        let vault = PeerVault {
            host: &host,
            listed: &listed,
        };
        vault::send_for_peer(storage.as_ref(), &vault, &given, jiff::Timestamp::now())
    })
    .await;
    let result = match sent {
        Ok(Ok(result)) => result,
        Ok(Err(not)) => {
            let id = &peer.daemon_id;
            tracing::warn!(daemon_id = %id, ?not, "a peer gave bytes that are not its vault");
            return None;
        }
        Err(e) => {
            tracing::warn!(error = %e, "the cloud send of a peer vault stopped");
            return None;
        }
    };
    // A long send holds up the claim round past the hold of the claim, so renew it here. A
    // refused renewal stamps no hash, so the next claimer sees the vault still pending.
    if claim::claim_peer(peer, &sender.daemon_id).await != Claimed::Taken {
        let (id, vault_id) = (&peer.daemon_id, &result.vault_id);
        tracing::warn!(daemon_id = %id, %vault_id, "a send result was not recorded on the peer");
        return None;
    }
    post_result(peer, key, &sender.daemon_id, &result).await;
    Some(result.hash)
}

/// Post `result` to `peer`, which records it as a send of its own.
async fn post_result(peer: &PeerDescriptor, key: &VaultKey, main: &str, result: &SendResult) {
    let post = ResultPost {
        main,
        repo: &key.repo,
        checkout: key.checkout.as_deref(),
        result,
    };
    let body = match serde_json::to_value(&post) {
        Ok(body) => body,
        Err(e) => {
            tracing::warn!(error = %e, "the result of a send could not be written");
            return;
        }
    };
    match peer::client::post_json(peer, RESULT_PATH, &body).await {
        Ok((200, _)) => {}
        Ok((status, _)) => {
            tracing::info!(daemon_id = %peer.daemon_id, status, "the peer did not record a send");
        }
        Err(e) => {
            let error = format!("{e:#}");
            tracing::info!(daemon_id = %peer.daemon_id, %error, "the peer did not record a send");
        }
    }
}
