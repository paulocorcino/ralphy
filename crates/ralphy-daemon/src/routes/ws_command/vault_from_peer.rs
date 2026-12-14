//! The vault verbs that another daemon relays to this one, on `/api/peer/command`, for the
//! operator of its ADE (ADR-0092 D3a, D10a, D10b). This daemon keeps the vault and runs the
//! verb; the relay grant decides which verbs the relay reaches.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::http::HeaderMap;
use ralphy_cloud_storage::CloudStorage;
use serde_json::Value;

use super::vault_verbs::vault_failure;
use super::{repo_ref, store_dir};
use crate::protocol::Command;
use crate::routes::api_peer::PeerPaths;
use crate::routes::{blocking_read, request_may_carry_a_secret};
use crate::vault::{self, Ungranted, VaultCaller, VaultVerb, GRANT_FIELD, GRANT_HEADER};
use crate::{dispatch, DaemonFailure};

/// The one reply to a relayed vault verb, or `None` when `verb` is not a vault verb.
pub(crate) async fn relayed_vault_reply(
    paths: &PeerPaths,
    cmd: &Command,
    verb: dispatch::Verb,
    headers: &HeaderMap,
) -> Option<Value> {
    // This daemon reads the path of an add itself: an absolute path of its own OS.
    let verb = VaultVerb::of_command(verb, &cmd.payload)?;
    let relayed = Relayed {
        verb,
        registry_path: paths.registry.clone(),
        store: store_dir(&paths.peers),
        storage: paths.cloud_storage.clone(),
        slug: repo_ref(cmd).to_owned(),
        payload: cmd.payload.clone(),
        grant: presented_grant(headers),
        secret_ok: request_may_carry_a_secret(headers),
    };
    // scrypt takes about a second: the verb runs off the runtime.
    let reply = blocking_read(move || relayed.reply()).await;
    Some(reply.unwrap_or_else(|| vault_failure(DaemonFailure::VaultUnavailable, &[])))
}

/// The caller of a registry verb another daemon relayed: a relay, with a grant when the
/// payload's `repo` and `checkout` name a checkout the presented grant is for (D10c).
pub(crate) fn relay_caller(
    registry_path: &Path,
    peers_dir: &Path,
    cmd: &Command,
    headers: &HeaderMap,
) -> VaultCaller {
    let store = store_dir(peers_dir);
    let granted = presented_grant(headers).is_some_and(|grant| {
        vault::checkout_root(registry_path, repo_ref(cmd), &cmd.payload)
            .is_ok_and(|root| vault::grant_holds(&store, &grant, &root))
    });
    VaultCaller::Relay { granted }
}

fn presented_grant(headers: &HeaderMap) -> Option<Vec<u8>> {
    headers
        .get(GRANT_HEADER)
        .map(|value| value.as_bytes().to_vec())
}

/// A relayed vault verb, with what its reply needs.
struct Relayed {
    verb: VaultVerb,
    registry_path: PathBuf,
    store: PathBuf,
    slug: String,
    payload: Value,
    grant: Option<Vec<u8>>,
    secret_ok: bool,
    storage: Option<Arc<dyn CloudStorage>>,
}

impl Relayed {
    fn reply(&self) -> Value {
        let root = match vault::checkout_root(&self.registry_path, &self.slug, &self.payload) {
            Ok(root) => root,
            Err(e) => {
                let cause = e.to_string();
                return vault_failure(DaemonFailure::VaultCheckoutNotFound, &[("cause", &cause)]);
            }
        };
        let granted = self
            .grant
            .as_deref()
            .is_some_and(|grant| vault::grant_holds(&self.store, grant, &root));
        let caller = VaultCaller::Relay { granted };
        if let Some(refused) = vault::refusal(self.verb, caller, self.secret_ok) {
            return vault_failure(refused, &[]);
        }
        let mut reply = vault::run_with_cloud(
            self.verb,
            &root,
            &self.store,
            &self.payload,
            self.storage.as_deref(),
        );
        let granted = granted || self.grant_made(&root, &mut reply);
        mark_grant(&mut reply, granted);
        reply
    }

    /// Puts a new grant of the checkout at `root` in `reply` when the verb gave the right
    /// password. True when it did.
    fn grant_made(&self, root: &Path, reply: &mut Value) -> bool {
        let gave_it = vault::ungranted_relay(self.verb) == Ungranted::GivesThePassword;
        let Some(fields) = reply.as_object_mut().filter(|_| gave_it) else {
            return false;
        };
        let ok = fields.get("status").and_then(Value::as_str) == Some("ok");
        // `vault.check` answers ok with `right: false` for a wrong password.
        let right = fields.get("right").and_then(Value::as_bool) != Some(false);
        if !(ok && right) {
            return false;
        }
        match vault::make_grant(&self.store, root) {
            Ok(grant) => {
                fields.insert(GRANT_FIELD.into(), Value::String(grant));
                true
            }
            Err(e) => {
                tracing::warn!(error = format!("{e:#}"), "a relay grant was not kept");
                false
            }
        }
    }
}

/// Says in an ok reply whether the relay holds a grant. Without one, the reply lists no entry.
fn mark_grant(reply: &mut Value, granted: bool) {
    let Some(fields) = reply.as_object_mut() else {
        return;
    };
    if fields.get("status").and_then(Value::as_str) != Some("ok") {
        return;
    }
    fields.insert("granted".into(), Value::Bool(granted));
    if !granted {
        fields.remove("entries");
    }
}
