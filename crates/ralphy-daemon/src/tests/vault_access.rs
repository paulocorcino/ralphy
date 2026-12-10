//! The access rule of the vault verbs on `POST /api/command` (ADR-0092 D3, D10).

use super::*;

const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// The name of every vault verb of the registry. A vault verb added to the registry and not
/// named here fails this list, so the access tests cover it.
pub(super) fn every_vault_verb() -> Vec<&'static str> {
    const NAMES: [&str; 25] = [
        "vault.state",
        "vault.create",
        "vault.open",
        "vault.attributes",
        "vault.check",
        "vault.password",
        "vault.list",
        "vault.add",
        "vault.remove",
        "vault.ignore",
        "vault.secrets",
        "vault.reveal",
        "vault.secret.save",
        "vault.secret.remove",
        "vault.field.remove",
        "vault.show",
        "vault.env",
        "vault.set",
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

/// The vault verbs of the CLI, which a bearer caller reaches (ADR-0092 D10).
const CLI_VERBS: [&str; 5] = [
    "vault.list",
    "vault.show",
    "vault.env",
    "vault.set",
    "vault.add",
];

#[tokio::test]
async fn a_bearer_caller_is_refused_every_vault_verb_but_those_of_the_cli() {
    let store = Store::new();
    let mut payload = passwords("owner/vault", "correct-horse-vault-c27-bearer");
    payload["path"] = serde_json::json!("app.env");
    std::fs::write(store.path().join("checkout/app.env"), "A=1").expect("the file");
    let operator_only = every_vault_verb()
        .into_iter()
        .filter(|v| !CLI_VERBS.contains(v));
    for verb in operator_only {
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
async fn a_cli_verb_finds_its_checkout_by_its_folder_and_not_by_its_repo() {
    let store = Store::new();
    let headers = [("authorization", "Bearer tok")];
    let cwd = store.path().join("checkout");
    let payload = serde_json::json!({ "repo": "owner/other", "cwd": cwd.to_string_lossy() });
    let reply = command(store.router(bearer()), "vault.list", payload, &headers).await;
    assert_eq!(reply["failure"]["code"], "vault-missing", "{reply}");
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

/// A vault made in the checkout by the operator, with the secret `api` whose hidden field
/// `value` holds `hidden`.
async fn vault_with_a_secret(store: &Store, password: &str, hidden: &str) {
    let local = [("host", "127.0.0.1")];
    let fields = serde_json::json!([{ "name": "value", "kind": "hidden", "value": hidden }]);
    let save = serde_json::json!({ "repo": "owner/vault", "secret": "api", "fields": fields });
    for (verb, payload) in [
        ("vault.create", passwords("owner/vault", password)),
        ("vault.secret.save", save),
    ] {
        let reply = command(
            store.router(auth::AuthState::localhost()),
            verb,
            payload,
            &local,
        )
        .await;
        assert_eq!(reply["status"], "ok", "{verb}: {reply}");
    }
}

fn reveal_api() -> serde_json::Value {
    serde_json::json!({ "repo": "owner/vault", "secret": "api", "field": "value" })
}

#[tokio::test]
async fn reveal_is_refused_to_a_bearer_caller() {
    const MARKER: &str = "correct-horse-vault-hidden-c16-bearer";
    let store = Store::new();
    vault_with_a_secret(&store, "correct-horse-vault-c16-bearer", MARKER).await;
    let headers = [("authorization", "Bearer tok")];
    let reply = command(
        store.router(bearer()),
        "vault.reveal",
        reveal_api(),
        &headers,
    )
    .await;
    assert_failure(
        &reply,
        "vault-operator-only",
        "only the ADE can do this with a vault",
    );
    assert!(!reply.to_string().contains(MARKER), "{reply}");
}

#[tokio::test]
async fn a_hidden_value_verb_is_refused_on_a_forwarded_request() {
    const MARKER: &str = "correct-horse-vault-hidden-forwarded";
    let store = Store::new();
    vault_with_a_secret(&store, "correct-horse-vault-forwarded", MARKER).await;
    let fields = serde_json::json!([{ "name": "value", "kind": "hidden", "value": "other" }]);
    let save = serde_json::json!({ "repo": "owner/vault", "secret": "api", "fields": fields });
    let headers = [("host", "127.0.0.1"), ("x-forwarded-for", "203.0.113.9")];
    for (verb, payload) in [("vault.reveal", reveal_api()), ("vault.secret.save", save)] {
        let router = store.router(auth::AuthState::localhost());
        let reply = command(router, verb, payload, &headers).await;
        assert_eq!(
            reply["failure"]["code"], "vault-secret-in-clear",
            "{verb}: {reply}"
        );
        assert!(!reply.to_string().contains(MARKER), "{verb}: {reply}");
    }
    let local = [("host", "127.0.0.1")];
    let router = store.router(auth::AuthState::localhost());
    let revealed = command(router, "vault.reveal", reveal_api(), &local).await;
    assert_eq!(
        revealed["value"], MARKER,
        "the refused save changed the value"
    );
}

/// A log writer that keeps every line in memory.
#[derive(Clone, Default)]
struct Written(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("the log").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Written {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[tokio::test]
async fn no_log_line_or_audit_record_carries_a_secret_value() {
    const MARKER: &str = "correct-horse-vault-hidden-c17-log";
    // The verbs run on the blocking pool, so the logger is the global one. Nextest runs each
    // test in its own process; no other test of this crate sets it.
    let written = Written::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(written.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    tracing::subscriber::set_global_default(subscriber).expect("the global logger is free");

    let store = Store::new();
    vault_with_a_secret(&store, "correct-horse-vault-c17-log", MARKER).await;
    let local = [("host", "127.0.0.1")];
    let router = store.router(auth::AuthState::localhost());
    let revealed = command(router, "vault.reveal", reveal_api(), &local).await;
    assert_eq!(revealed["value"], MARKER, "{revealed}");

    let audit = std::fs::read_to_string(store.path().join("daemon-audit.jsonl"))
        .expect("the audit log is written");
    assert!(audit.contains("\"vault.secret.save\""), "{audit}");
    assert!(
        !audit.contains(MARKER),
        "an audit record holds the value: {audit}"
    );
    let log = String::from_utf8_lossy(&written.0.lock().expect("the log")).into_owned();
    assert!(
        log.contains("a vault secret was saved"),
        "the save logged nothing: {log}"
    );
    assert!(!log.contains(MARKER), "a log line holds the value: {log}");
}
