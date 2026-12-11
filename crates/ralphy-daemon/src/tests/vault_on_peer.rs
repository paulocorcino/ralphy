//! A vault verb for a checkout of a peer, on `POST /api/command`: this daemon relays it to the
//! peer for the operator, with the relay grant it keeps (ADR-0092 D3a, D10a, D10b, D10d).

use std::sync::Mutex;

use super::vault_access::{assert_failure, bearer, command, passwords, Store};
use super::*;

const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const LOCAL: (&str, &str) = ("host", "127.0.0.1");
const GRANT: &str = "x-ralphy-vault-grant";

/// Writes the descriptor of a peer on loopback `port` into the store at `store`.
fn announce_peer(store: &Path, port: u16) {
    peer::write_descriptor(
        store,
        &peer::PeerDescriptor {
            daemon_id: PEER_ID.into(),
            name: "other".into(),
            avatar: "🐺".into(),
            address: "127.0.0.1".into(),
            port,
            environment: "WSL: Ubuntu".into(),
            os: String::new(),
            token: "tok".into(),
            protocol_version: peer::PEER_PROTOCOL_VERSION,
            tunnel: None,
            nudge: None,
        },
    )
    .expect("the peer descriptor");
}

async fn serve(app: Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let port = listener.local_addr().expect("the bound address").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

/// One request a fake peer took: its grant header and its command.
#[derive(Debug, Clone)]
struct Taken {
    grant: Option<String>,
    command: serde_json::Value,
}

/// A fake peer that answers `/api/peer/command` with `answer` of the verb, and keeps each
/// request it took.
#[derive(Clone)]
struct FakePeer {
    taken: Arc<Mutex<Vec<Taken>>>,
}

impl FakePeer {
    async fn start(store: &Path, answer: fn(&str) -> serde_json::Value) -> FakePeer {
        let taken = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&taken);
        let app = Router::new().route(
            "/api/peer/command",
            axum::routing::post(
                move |headers: axum::http::HeaderMap, body: axum::Json<serde_json::Value>| {
                    let grant = headers
                        .get(GRANT)
                        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
                    let verb = body.0["verb"].as_str().unwrap_or("").to_owned();
                    let taken = Taken {
                        grant,
                        command: body.0,
                    };
                    kept.lock().expect("the requests").push(taken);
                    std::future::ready(axum::Json(answer(&verb)))
                },
            ),
        );
        announce_peer(store, serve(app).await);
        FakePeer { taken }
    }

    fn taken(&self) -> Vec<Taken> {
        self.taken.lock().expect("the requests").clone()
    }
}

fn ok_with_a_grant(_verb: &str) -> serde_json::Value {
    serde_json::json!({ "status": "ok", "state": "open", "granted": true, "relay_grant": "g-1" })
}

fn peer_repo(slug: &str) -> String {
    format!("{PEER_ID}/{slug}")
}

#[tokio::test]
async fn the_vault_of_a_peer_opens_and_reveals_through_the_relay() {
    const HIDDEN: &str = "correct-horse-vault-peer-hidden";
    let peer_store = Store::new();
    let peer_router = peer_store.router(bearer());
    let main = Store::new();
    announce_peer(main.path(), serve(peer_router).await);
    let repo = peer_repo("owner/vault");
    let password = "correct-horse-vault-peer-open";
    let router = || main.router(auth::AuthState::localhost());
    let created = command(
        router(),
        "vault.create",
        passwords(&repo, password),
        &[LOCAL],
    )
    .await;
    assert_eq!(created["status"], "ok", "{created}");
    assert!(
        created.get("relay_grant").is_none(),
        "the browser never sees it: {created}"
    );
    let fields = serde_json::json!([{ "name": "value", "kind": "hidden", "value": HIDDEN }]);
    let save = serde_json::json!({ "repo": repo, "secret": "api", "fields": fields });
    let saved = command(router(), "vault.secret.save", save, &[LOCAL]).await;
    assert_eq!(saved["status"], "ok", "{saved}");
    let reveal = serde_json::json!({ "repo": repo, "secret": "api", "field": "value" });
    let revealed = command(router(), "vault.reveal", reveal, &[LOCAL]).await;
    assert_eq!(revealed["value"], HIDDEN, "{revealed}");
    assert!(peer_store.path().join("checkout/.ralphy.vault").exists());
    assert!(!main.path().join("checkout/.ralphy.vault").exists());
}

#[tokio::test]
async fn the_grant_is_kept_sent_and_let_go_and_never_reaches_the_browser() {
    let main = Store::new();
    let fake = FakePeer::start(main.path(), |verb| match verb {
        "vault.open" => ok_with_a_grant(verb),
        _ => serde_json::json!({
            "status": "error", "message": "x", "failure": { "code": "vault-password-again" },
        }),
    })
    .await;
    let repo = peer_repo("owner/kept");
    let router = || main.router(auth::AuthState::localhost());
    let open = serde_json::json!({ "repo": repo, "password": "correct-horse-vault-kept" });
    let opened = command(router(), "vault.open", open, &[LOCAL]).await;
    assert!(opened.get("relay_grant").is_none(), "{opened}");
    assert_eq!(opened["granted"], true, "{opened}");
    let list = serde_json::json!({ "repo": repo });
    for _ in 0..2 {
        command(router(), "vault.list", list.clone(), &[LOCAL]).await;
    }
    let grants: Vec<_> = fake.taken().into_iter().map(|t| t.grant).collect();
    assert_eq!(grants, [None, Some("g-1".to_owned()), None]);
    let sent = &fake.taken()[1].command;
    assert_eq!(sent["payload"]["repo"], "owner/kept", "{sent}");
}

#[tokio::test]
async fn a_reveal_never_reaches_the_peer_when_a_secret_may_not_travel() {
    let main = Store::new();
    let fake = FakePeer::start(main.path(), ok_with_a_grant).await;
    let reveal = serde_json::json!({
        "repo": peer_repo("owner/clear"), "secret": "api", "field": "value",
    });
    let forwarded = [LOCAL, ("x-forwarded-for", "203.0.113.9")];
    let router = || main.router(auth::AuthState::localhost());
    let reply = command(router(), "vault.reveal", reveal.clone(), &forwarded).await;
    assert_eq!(reply["failure"]["code"], "vault-secret-in-clear", "{reply}");
    assert_eq!(fake.taken().len(), 0, "the peer got nothing");
    command(router(), "vault.reveal", reveal, &[LOCAL]).await;
    assert_eq!(fake.taken().len(), 1, "a local reveal reaches the peer");
}

#[tokio::test]
async fn a_bearer_that_names_a_repo_of_a_peer_reaches_nothing() {
    let main = Store::new();
    let fake = FakePeer::start(main.path(), ok_with_a_grant).await;
    let repo = peer_repo("owner/bearer");
    let payload = serde_json::json!({ "repo": repo, "secret": "api", "field": "value" });
    let headers = [("authorization", "Bearer tok")];
    for verb in ["vault.list", "vault.reveal", "vault.show"] {
        let reply = command(main.router(bearer()), verb, payload.clone(), &headers).await;
        assert_eq!(reply["status"], "error", "{verb}: {reply}");
    }
    assert_eq!(fake.taken().len(), 0, "the peer got nothing");
    let router = main.router(auth::AuthState::localhost());
    command(router, "vault.list", payload, &[LOCAL]).await;
    assert_eq!(
        fake.taken().len(),
        1,
        "the operator's list reaches the peer"
    );
}

#[tokio::test]
async fn an_older_peer_is_named_with_the_advice_to_upgrade() {
    let answers: [fn(&str) -> serde_json::Value; 3] = [
        |_| {
            let failure = DaemonFailure::VaultOnAPeer.failure(&[]);
            wording::failure_reply(&failure)
        },
        |_| serde_json::json!({ "status": "error", "message": "unknown verb" }),
        |_| serde_json::json!({ "status": "ok", "state": "none", "granted": false }),
    ];
    let cause = "Ralphy on WSL: Ubuntu is older and cannot open this vault";
    for (row, answer) in answers.into_iter().enumerate() {
        let main = Store::new();
        FakePeer::start(main.path(), answer).await;
        let state = serde_json::json!({ "repo": peer_repo("owner/older") });
        let router = main.router(auth::AuthState::localhost());
        let reply = command(router, "vault.state", state, &[LOCAL]).await;
        if row < 2 {
            assert_failure(&reply, "vault-peer-older", cause);
        } else {
            assert_eq!(
                reply["state"], "none",
                "a newer peer's answer passes: {reply}"
            );
        }
    }
}

#[tokio::test]
async fn dir_list_sends_the_grant_of_the_peer_project_it_names() {
    let main = Store::new();
    let fake = FakePeer::start(main.path(), ok_with_a_grant).await;
    let repo = peer_repo("owner/files");
    let router = || main.router(auth::AuthState::localhost());
    let open = serde_json::json!({ "repo": repo, "password": "correct-horse-vault-files" });
    command(router(), "vault.open", open, &[LOCAL]).await;
    let list = serde_json::json!({ "daemon": PEER_ID, "repo": repo, "files": true });
    command(router(), "dir.list", list.clone(), &[LOCAL]).await;
    let headers = [("authorization", "Bearer tok")];
    command(main.router(bearer()), "dir.list", list, &headers).await;
    let taken = fake.taken();
    assert_eq!(taken[1].grant.as_deref(), Some("g-1"), "{taken:?}");
    assert_eq!(
        taken[1].command["payload"]["repo"], "owner/files",
        "{taken:?}"
    );
    assert_eq!(taken[2].grant, None, "a bearer sends no grant: {taken:?}");
}
