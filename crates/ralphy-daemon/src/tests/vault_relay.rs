//! The vault verbs another daemon relays to this one on `/api/peer/command` (ADR-0092 D10a,
//! D10b): the relay grant decides which verbs a relay reaches.

use super::*;

const PASSWORD: &str = "correct-horse-vault-relay-peer";
const HIDDEN: &str = "correct-horse-vault-relay-hidden";
const LOCAL: (&str, &str) = ("host", "127.0.0.1");

/// A peer's store in a temp folder with two registered checkouts, `owner/a` and `owner/b`,
/// each with a file `app.env`, and a folder `outside` with one file `token.txt`.
struct Peer {
    dir: tempfile::TempDir,
}

impl Peer {
    fn new() -> Peer {
        let dir = tempfile::tempdir().expect("a temp store");
        let mut store = registry::RegistryStore::default();
        for name in ["a", "b"] {
            let checkout = dir.path().join(name);
            std::fs::create_dir(&checkout).expect("the checkout folder");
            std::fs::write(checkout.join("app.env"), "A=1").expect("the file");
            store.upsert(&format!("owner/{name}"), &checkout.to_string_lossy());
        }
        registry::save_to(&store, &dir.path().join("repos.toml")).expect("the registry");
        std::fs::create_dir(dir.path().join("outside")).expect("the outside folder");
        std::fs::write(dir.path().join("outside/token.txt"), "x").expect("the outside file");
        Peer { dir }
    }

    /// POSTs one relayed command with `headers`, and returns its reply.
    async fn relay(
        &self,
        verb: &str,
        payload: serde_json::Value,
        headers: &[(&str, &str)],
    ) -> serde_json::Value {
        let body = serde_json::json!({ "id": 1, "verb": verb, "payload": payload });
        let mut request = Request::builder()
            .method("POST")
            .uri("/api/peer/command")
            .header(header::CONTENT_TYPE, "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request
            .body(Body::from(body.to_string()))
            .expect("the request builds");
        let resp = fleet_router(self.dir.path().join("repos.toml"))
            .oneshot(request)
            .await
            .expect("the route answers");
        assert_eq!(resp.status(), StatusCode::OK);
        serde_json::from_str(&body_text(resp).await).expect("the reply is JSON")
    }

    /// Makes the vault of `owner/<name>` through the relay, and returns its grant.
    async fn create(&self, name: &str) -> String {
        let payload = serde_json::json!({
            "repo": format!("owner/{name}"), "password": PASSWORD, "confirm": PASSWORD,
        });
        let reply = self.relay("vault.create", payload, &[LOCAL]).await;
        assert_eq!(reply["status"], "ok", "{reply}");
        assert_eq!(reply["granted"], true, "{reply}");
        reply["relay_grant"]
            .as_str()
            .expect("a right password makes a grant")
            .to_owned()
    }
}

/// The payload of every vault verb on `owner/a`, with the fields each one reads.
fn payload_a() -> serde_json::Value {
    let fields = serde_json::json!([{ "name": "value", "kind": "hidden", "value": HIDDEN }]);
    serde_json::json!({
        "repo": "owner/a", "password": PASSWORD, "confirm": PASSWORD, "path": "app.env",
        "secret": "api", "field": "value", "fields": fields,
    })
}

fn code(reply: &serde_json::Value) -> &str {
    reply["failure"]["code"].as_str().unwrap_or("")
}

/// The verbs a relay with no grant reaches (D10a).
const UNGRANTED: [&str; 4] = ["vault.state", "vault.create", "vault.open", "vault.check"];

#[tokio::test]
async fn a_relay_reaches_the_password_verbs_and_with_a_grant_every_verb() {
    let peer = Peer::new();
    let grant = peer.create("a").await;
    for verb in vault_access::every_vault_verb() {
        let reply = peer.relay(verb, payload_a(), &[LOCAL]).await;
        if UNGRANTED.contains(&verb) {
            assert_ne!(code(&reply), "vault-password-again", "{verb}: {reply}");
        } else {
            assert_eq!(code(&reply), "vault-password-again", "{verb}: {reply}");
        }
    }
    let state = peer.relay("vault.state", payload_a(), &[LOCAL]).await;
    assert_eq!(state["state"], "open", "{state}");
    assert_eq!(state["granted"], false, "{state}");
    assert!(
        state.get("entries").is_none(),
        "no grant lists no entry: {state}"
    );
    let headers = [LOCAL, ("x-ralphy-vault-grant", grant.as_str())];
    let state = peer.relay("vault.state", payload_a(), &headers).await;
    assert_eq!(state["granted"], true, "{state}");
    assert_eq!(state["entries"], serde_json::json!([]), "{state}");
    for verb in ["vault.add", "vault.secret.save", "vault.list"] {
        let reply = peer.relay(verb, payload_a(), &headers).await;
        assert_eq!(reply["status"], "ok", "{verb}: {reply}");
        assert_eq!(reply["granted"], true, "{verb}: {reply}");
    }
    let revealed = peer.relay("vault.reveal", payload_a(), &headers).await;
    assert_eq!(revealed["value"], HIDDEN, "{revealed}");
    let listed = peer.relay("vault.list", payload_a(), &headers).await;
    assert_eq!(listed["entries"][0]["path"], "app.env", "{listed}");
}

#[tokio::test]
async fn a_grant_the_peer_did_not_make_or_of_another_checkout_is_refused() {
    let peer = Peer::new();
    let grant_a = peer.create("a").await;
    let grant_b = peer.create("b").await;
    let forged = "0".repeat(64);
    for grant in [forged.as_str(), grant_b.as_str()] {
        let headers = [LOCAL, ("x-ralphy-vault-grant", grant)];
        let reply = peer.relay("vault.reveal", payload_a(), &headers).await;
        assert_eq!(code(&reply), "vault-password-again", "{reply}");
        assert!(!reply.to_string().contains(HIDDEN), "{reply}");
    }
    let headers = [LOCAL, ("x-ralphy-vault-grant", grant_a.as_str())];
    let reply = peer.relay("vault.secrets", payload_a(), &headers).await;
    assert_eq!(reply["status"], "ok", "the grant of a reaches a: {reply}");
}

#[tokio::test]
async fn a_right_password_check_makes_a_grant_and_a_wrong_one_does_not() {
    let peer = Peer::new();
    peer.create("a").await;
    let mut wrong = payload_a();
    wrong["password"] = serde_json::json!("not-the-password-of-the-vault");
    let reply = peer.relay("vault.check", wrong, &[LOCAL]).await;
    assert_eq!(reply["right"], false, "{reply}");
    assert!(reply.get("relay_grant").is_none(), "{reply}");
    let reply = peer.relay("vault.check", payload_a(), &[LOCAL]).await;
    assert_eq!(reply["right"], true, "{reply}");
    let grant = reply["relay_grant"].as_str().expect("a grant");
    let headers = [LOCAL, ("x-ralphy-vault-grant", grant)];
    let listed = peer.relay("vault.list", payload_a(), &headers).await;
    assert_eq!(listed["status"], "ok", "{listed}");
}

/// Each relay runs on a new router, so the peer reads its grants again as after a restart.
#[tokio::test]
async fn a_grant_lasts_across_a_restart_until_a_new_password() {
    let peer = Peer::new();
    let grant = peer.create("a").await;
    let headers = [LOCAL, ("x-ralphy-vault-grant", grant.as_str())];
    let listed = peer.relay("vault.list", payload_a(), &headers).await;
    assert_eq!(listed["status"], "ok", "{listed}");
    let changed = peer.relay("vault.password", payload_a(), &headers).await;
    assert_eq!(changed["status"], "ok", "{changed}");
    let reply = peer.relay("vault.list", payload_a(), &headers).await;
    assert_eq!(code(&reply), "vault-password-again", "{reply}");
}

#[tokio::test]
async fn a_hidden_value_verb_is_refused_on_a_relay_that_may_cross_in_clear() {
    let peer = Peer::new();
    let grant = peer.create("a").await;
    let granted = ("x-ralphy-vault-grant", grant.as_str());
    let saved = peer
        .relay("vault.secret.save", payload_a(), &[LOCAL, granted])
        .await;
    assert_eq!(saved["status"], "ok", "{saved}");
    let forwarded = [LOCAL, granted, ("x-forwarded-for", "203.0.113.9")];
    let reply = peer.relay("vault.reveal", payload_a(), &forwarded).await;
    assert_eq!(code(&reply), "vault-secret-in-clear", "{reply}");
    assert!(!reply.to_string().contains(HIDDEN), "{reply}");
    let reply = peer
        .relay("vault.reveal", payload_a(), &[LOCAL, granted])
        .await;
    assert_eq!(reply["value"], HIDDEN, "{reply}");
}

#[tokio::test]
async fn dir_list_on_a_relay_lists_files_only_with_a_grant_of_the_repo() {
    let peer = Peer::new();
    let grant = peer.create("a").await;
    let outside = peer.dir.path().join("outside");
    let folder = format!("{}{}", outside.display(), std::path::MAIN_SEPARATOR);
    let ask = serde_json::json!({ "path": folder, "files": true, "repo": "owner/a" });
    let plain = peer.relay("dir.list", ask.clone(), &[LOCAL]).await;
    assert_eq!(plain["status"], "ok", "{plain}");
    assert!(plain.get("files").is_none(), "{plain}");
    let headers = [LOCAL, ("x-ralphy-vault-grant", grant.as_str())];
    let listed = peer.relay("dir.list", ask, &headers).await;
    assert_eq!(
        listed["files"],
        serde_json::json!(["token.txt"]),
        "{listed}"
    );
    let other = serde_json::json!({ "path": folder, "files": true, "repo": "owner/b" });
    let refused = peer.relay("dir.list", other, &headers).await;
    assert!(refused.get("files").is_none(), "{refused}");
}

/// The relay holds a live grant and types the password: the identity is replaced, the old
/// grants end, and the reply carries a grant that works.
#[tokio::test]
async fn a_replaced_identity_gives_the_relay_that_typed_the_password_a_new_grant() {
    let peer = Peer::new();
    sealed::ensure_store_key(peer.dir.path()).expect("a store key");
    let git = std::process::Command::new("git")
        .arg("-C")
        .arg(peer.dir.path().join("a"))
        .args(["init", "-q"])
        .output()
        .expect("git is on PATH in the test environment");
    assert!(git.status.success(), "git init: {git:?}");
    let old = peer.create("a").await;
    let held = [LOCAL, ("x-ralphy-vault-grant", old.as_str())];

    let reply = peer.relay("vault.check", payload_a(), &held).await;
    assert_eq!(reply["status"], "ok", "{reply}");
    let new = reply["relay_grant"].as_str().expect("a new grant");
    assert_ne!(new, old, "{reply}");

    let stale = peer.relay("vault.list", payload_a(), &held).await;
    assert_eq!(code(&stale), "vault-password-again", "the old grant ended");
    let headers = [LOCAL, ("x-ralphy-vault-grant", new)];
    let listed = peer.relay("vault.list", payload_a(), &headers).await;
    assert_eq!(listed["status"], "ok", "{listed}");
}
