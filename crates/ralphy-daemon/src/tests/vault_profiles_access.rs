//! Only the operator changes the profiles of a vault secret (ADR-0092 D17).

use super::vault_access::{assert_failure, bearer, command, passwords, Store};
use super::*;

#[tokio::test]
async fn a_bearer_cannot_change_the_profiles_of_a_secret() {
    let store = Store::new();
    let local = [("host", "127.0.0.1")];
    let fields = serde_json::json!([{ "name": "value", "kind": "hidden", "value": "v" }]);
    let save = serde_json::json!({
        "repo": "owner/vault", "secret": "api", "fields": fields, "profiles": ["dev"],
    });
    let password = "correct-horse-vault-c42-profiles";
    for (verb, payload) in [
        ("vault.create", passwords("owner/vault", password)),
        ("vault.secret.save", save),
    ] {
        let router = store.router(auth::AuthState::localhost());
        let reply = command(router, verb, payload, &local).await;
        assert_eq!(reply["status"], "ok", "{verb}: {reply}");
    }
    let cwd = store.path().join("checkout");
    let change = serde_json::json!({
        "repo": "owner/vault", "secret": "api", "profiles": ["prod"],
        "cwd": cwd.to_string_lossy(),
    });
    let headers = [("authorization", "Bearer tok")];
    let reply = command(
        store.router(bearer()),
        "vault.secret.save",
        change,
        &headers,
    )
    .await;
    assert_failure(
        &reply,
        "vault-operator-only",
        "only the ADE can do this with a vault",
    );
    let router = store.router(auth::AuthState::localhost());
    let list = serde_json::json!({ "repo": "owner/vault" });
    let listed = command(router, "vault.secrets", list, &local).await;
    assert_eq!(
        listed["secrets"][0]["profiles"],
        serde_json::json!(["dev"]),
        "{listed}"
    );
}
