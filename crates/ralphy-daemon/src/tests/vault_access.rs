//! The access rule of the vault verbs on `POST /api/command` (ADR-0092 D3, D10).

use super::*;

const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// The name of every vault verb of the registry. A vault verb added to the registry and not
/// named here fails this list, so the access tests cover it.
pub(super) fn every_vault_verb() -> Vec<&'static str> {
    const NAMES: [&str; 15] = [
        "vault.state",
        "vault.create",
        "vault.open",
        "vault.attributes",
        "vault.list",
        "vault.add",
        "vault.remove",
        "vault.ignore",
        "vault.read",
        "vault.restore",
        "vault.sides",
        "vault.pick",
        "vault.other",
        "vault.copy",
        "vault.discard",
    ];
    let of = |verb: &dispatch::Verb| vault::VaultVerb::of(*verb);
    let registry = dispatch::Verb::ALL.iter().filter_map(of).count();
    assert_eq!(
        NAMES.len(),
        registry,
        "a vault verb of the registry is not named here"
    );
    for name in NAMES {
        let verb = dispatch::Verb::from_query(name);
        assert!(
            verb.as_ref().and_then(of).is_some(),
            "{name} is not a vault verb"
        );
    }
    NAMES.to_vec()
}

/// A daemon store in a temp folder with one registered checkout, `owner/vault`.
struct Store {
    dir: tempfile::TempDir,
}

impl Store {
    fn new() -> Store {
        let dir = tempfile::tempdir().expect("a temp store");
        std::fs::create_dir(dir.path().join("checkout")).expect("the checkout folder");
        let mut store = registry::RegistryStore::default();
        store.upsert(
            "owner/vault",
            &dir.path().join("checkout").to_string_lossy(),
        );
        registry::save_to(&store, &dir.path().join("repos.toml")).expect("the registry");
        Store { dir }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn router(&self, auth: Arc<auth::AuthState>) -> Router {
        router(
            Some(identity::Identity {
                id: ulid::Ulid::nil(),
                name: "anvil".into(),
                avatar: "🐙".into(),
            }),
            self.path().join("repos.toml"),
            PathBuf::from("does-not-exist"),
            StorePaths::default(),
            Instant::now(),
            idle_shutdown(),
            auth,
        )
    }
}

fn bearer() -> Arc<auth::AuthState> {
    auth::AuthState::fixed(
        auth::AuthPolicy::Bearer("tok".into()),
        epoch::SessionEpoch::in_memory_detached(),
    )
}

/// POST one command to `/api/command` with `headers`, and return its reply.
async fn command(
    router: Router,
    verb: &str,
    payload: serde_json::Value,
    headers: &[(&str, &str)],
) -> serde_json::Value {
    let body = serde_json::json!({ "id": 1, "verb": verb, "payload": payload });
    let mut request = Request::builder()
        .method("POST")
        .uri("/api/command")
        .header(header::CONTENT_TYPE, "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let resp = router
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    serde_json::from_str(&body_text(resp).await).expect("the reply is JSON")
}

/// The reply is the catalog failure `code`, whose cause the ADE shows.
fn assert_failure(reply: &serde_json::Value, code: &str, cause: &str) {
    assert_eq!(reply["status"], "error", "{reply}");
    assert_eq!(reply["failure"]["domain"], "daemon", "{reply}");
    assert_eq!(reply["failure"]["code"], code, "{reply}");
    assert_eq!(reply["failure"]["text"]["cause"], cause, "{reply}");
}

fn passwords(repo: &str, password: &str) -> serde_json::Value {
    serde_json::json!({ "repo": repo, "password": password, "confirm": password })
}

#[tokio::test]
async fn a_bearer_caller_is_refused_every_vault_verb() {
    let store = Store::new();
    let mut payload = passwords("owner/vault", "correct-horse-vault-c27-bearer");
    payload["path"] = serde_json::json!("app.env");
    std::fs::write(store.path().join("checkout/app.env"), "A=1").expect("the file");
    for verb in every_vault_verb() {
        let headers = [("authorization", "Bearer tok")];
        let reply = command(store.router(bearer()), verb, payload.clone(), &headers).await;
        let cause = "only the ADE can do this with a vault";
        assert_failure(&reply, "vault-operator-only", cause);
    }
    let checkout = store.path().join("checkout");
    assert!(!checkout.join(".ralphy.vault").exists());
    assert!(!checkout.join(".gitattributes").exists());
    assert!(!checkout.join(".gitignore").exists());
    assert!(!store.path().join("vaults").exists());
}

#[tokio::test]
async fn a_password_verb_is_refused_on_a_forwarded_request() {
    let store = Store::new();
    let headers = [("host", "127.0.0.1"), ("x-forwarded-for", "203.0.113.9")];
    let payload = passwords("owner/vault", "correct-horse-vault-c28-forwarded");
    let reply = command(
        store.router(auth::AuthState::localhost()),
        "vault.open",
        payload,
        &headers,
    )
    .await;
    let cause = "a vault password is accepted only over https or from this computer";
    assert_failure(&reply, "vault-password-in-clear", cause);
}

#[tokio::test]
async fn a_vault_verb_for_a_repo_on_a_peer_is_answered_here() {
    let store = Store::new();
    let peer = std::net::TcpListener::bind("127.0.0.1:0").expect("the peer port binds");
    peer.set_nonblocking(true)
        .expect("the peer port does not block");
    let port = peer.local_addr().expect("the peer port").port();
    peer::write_descriptor(
        store.path(),
        &peer::PeerDescriptor {
            daemon_id: PEER_ID.into(),
            name: "other".into(),
            avatar: "🐺".into(),
            address: "127.0.0.1".into(),
            port,
            environment: "Linux".into(),
            os: String::new(),
            token: "tok".into(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            tunnel: None,
            nudge: None,
        },
    )
    .expect("the peer descriptor");
    let repo = format!("{PEER_ID}/owner/vault");
    let reply = command(
        store.router(auth::AuthState::localhost()),
        "vault.state",
        serde_json::json!({ "repo": repo }),
        &[("host", "127.0.0.1")],
    )
    .await;
    let cause = "the vault of a project on another computer is not available here yet";
    assert_failure(&reply, "vault-on-a-peer", cause);
    assert!(
        matches!(peer.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
        "nothing was sent to the peer"
    );
}

#[tokio::test]
async fn the_audit_record_of_a_vault_verb_has_no_password() {
    let store = Store::new();
    let password = "correct-horse-vault-c211-audit";
    let local = [("host", "127.0.0.1")];
    for verb in ["vault.create", "vault.open"] {
        let router = store.router(auth::AuthState::localhost());
        let reply = command(router, verb, passwords("owner/vault", password), &local).await;
        assert_eq!(reply["status"], "ok", "{verb}: {reply}");
    }
    let audit = std::fs::read_to_string(store.path().join("daemon-audit.jsonl"))
        .expect("the audit log is written");
    assert!(audit.contains("\"vault.open\""), "{audit}");
    assert!(audit.contains("owner/vault"), "{audit}");
    assert!(!audit.contains(password), "{audit}");
}
