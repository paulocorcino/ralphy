//! A main daemon and its peer: the peer is the daemon router on a port of its own, with no
//! storage provider; the main daemon is the sender, with `InMemory`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ralphy_cloud_storage::{CloudStorage, InMemory, Space};
use tokio::sync::mpsc::unbounded_channel;

use super::claim::Claimed;
use super::{run, CloudSender, Inbox, SendNow, Sends, Timing, VaultKey};
use crate::main_claim::SharedClaim;
use crate::peer::{self, PeerDescriptor};
use crate::routes::RouterDependencies;
use crate::routes::{router_with_cloud_claim, store_identity, PeerDir, PeerPollers};
use crate::{attention, auth, identity, mux, session, StorePaths};

pub(super) const PEER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
pub(super) const REPO: &str = "owner/project";
pub(super) const MAIN_A: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAA";
pub(super) const PASSWORD: &str = "cloud-sender-test-password";
const TOKEN: &str = "peer-token";

/// The delays of a sender under test.
pub(super) const FAST: Timing = Timing {
    send_delay: Duration::from_millis(50),
    list_every: Duration::from_millis(100),
    claim_every: Duration::from_millis(100),
};

pub(super) fn shutdown() -> tokio::sync::watch::Receiver<bool> {
    let (tx, rx) = tokio::sync::watch::channel(false);
    Box::leak(Box::new(tx));
    rx
}

/// A peer daemon on a loopback port: its store, its project with a vault, and its claim.
pub(super) struct Peer {
    pub(super) dir: tempfile::TempDir,
    pub(super) project: PathBuf,
    pub(super) descriptor: PeerDescriptor,
    pub(super) claim: SharedClaim,
    /// The query of each ask for vault bytes the peer took.
    pub(super) vault_asks: Arc<Mutex<Vec<String>>>,
}

/// How a test peer is set up.
#[derive(Clone, Copy, Default)]
pub(super) struct PeerSetup {
    /// The peer's vault space switch.
    pub(super) switch_on: bool,
    /// The storage provider of the peer is connected.
    pub(super) own_connection: bool,
    /// The peer lists no send of its vault yet; else a send before the test is recorded.
    pub(super) never_sent: bool,
}

/// A peer that registers `REPO` with a new vault, served on `127.0.0.1:0`.
pub(super) async fn start_peer(setup: PeerSetup) -> Peer {
    let dir = tempfile::tempdir().expect("a temp dir");
    let project = registered_vault(dir.path());
    if setup.switch_on {
        crate::vault::set_vault_space(dir.path(), true).expect("the switch is on");
    }
    let registry = dir.path().join("repos.toml");
    if !setup.never_sent {
        record_a_send_before(dir.path(), &registry);
    }
    let storage = setup.own_connection.then(connected).unwrap_or_default();
    let dependencies = RouterDependencies {
        auth: auth::AuthState::localhost(),
        roster_locator: Arc::new(session::Agent::locate_program),
        page_sockets: mux::Sockets::default(),
        operations: mux::Sockets::default(),
        neighbor_ports: None,
        quota_tick: false,
        engines: ralphy_containers::EngineSearch::default(),
        cloud_storage: Some(shared(&storage)),
    };
    let me = identity::Identity {
        id: PEER_ID.parse().expect("a ulid"),
        name: "Peer-Host".into(),
        avatar: "🐺".into(),
    };
    let (app, claim) = router_with_cloud_claim(
        store_identity(Some(me), &registry),
        registry,
        (PathBuf::from("does-not-exist"), StorePaths::default()),
        (Instant::now(), attention::tick::EVERY),
        (shutdown(), dependencies),
    );
    let vault_asks = Arc::new(Mutex::new(Vec::new()));
    let app = app.layer(axum::middleware::from_fn_with_state(
        Arc::clone(&vault_asks),
        note_vault_ask,
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a loopback port");
    let port = listener.local_addr().expect("the bound address").port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let descriptor = PeerDescriptor {
        daemon_id: PEER_ID.into(),
        name: "peer".into(),
        avatar: "🐺".into(),
        address: "127.0.0.1".into(),
        port,
        environment: "WSL: Ubuntu".into(),
        os: String::new(),
        token: TOKEN.into(),
        protocol_version: peer::PEER_PROTOCOL_VERSION,
        tunnel: None,
        nudge: None,
    };
    Peer {
        dir,
        project,
        descriptor,
        claim,
        vault_asks,
    }
}

/// Keeps the query of each ask for vault bytes in `asks`.
async fn note_vault_ask(
    axum::extract::State(asks): axum::extract::State<Arc<Mutex<Vec<String>>>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if req.uri().path() == "/api/cloud-storage/main/vault" {
        let query = req.uri().query().unwrap_or_default().to_owned();
        asks.lock().expect("the asks lock").push(query);
    }
    next.run(req).await
}

/// How many asks for vault bytes the main daemon `main` made of `peer`.
pub(super) fn vault_asks_of(peer: &Peer, main: &str) -> usize {
    let asks = peer.vault_asks.lock().expect("the asks lock");
    let by = format!("main={main}");
    asks.iter()
        .filter(|query| query.split('&').any(|p| p == by))
        .count()
}

/// `storage` as the port the sender takes.
pub(super) fn shared<S: CloudStorage + 'static>(storage: &Arc<S>) -> Arc<dyn CloudStorage> {
    let same: Arc<S> = Arc::clone(storage);
    same
}

/// A storage provider that is connected.
pub(super) fn connected() -> Arc<InMemory> {
    let storage = Arc::new(InMemory::new());
    storage.connect().expect("connect");
    storage
}

/// Records in the store `dir` a send of its one vault made before the test.
fn record_a_send_before(dir: &Path, registry: &Path) {
    let list = crate::vault::vault_list(registry, dir, false, "peer").expect("a vault list");
    let id = list.vaults[0].vault_id.clone().expect("a vault id");
    let path = dir.join("cloud-vaults.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| r#"{"version":1}"#.into());
    let mut states: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    states["vaults"][id.as_str()] = serde_json::json!({ "state": "sent" });
    std::fs::write(&path, states.to_string()).expect("write the state file");
}

/// The store `dir` registers `REPO` at `dir/project`, which holds a new vault.
fn registered_vault(dir: &Path) -> PathBuf {
    let project = dir.join("project");
    std::fs::create_dir_all(&project).expect("a project folder");
    let payload = serde_json::json!({ "password": PASSWORD, "confirm": PASSWORD });
    let made = crate::vault::run(crate::vault::VaultVerb::Create, &project, dir, &payload);
    assert_eq!(made["status"], "ok", "{made}");
    let mut repos = crate::registry::RegistryStore::default();
    repos.upsert(REPO, &project.to_string_lossy());
    crate::registry::save_to(&repos, &dir.join("repos.toml")).expect("a registry");
    project
}

#[tokio::test]
async fn a_vault_write_in_a_peer_checkout_nudges_its_root() {
    let peer = start_peer(PeerSetup::default()).await;
    let vault = peer.project.join(crate::vault::FILE_NAME);
    std::fs::remove_file(&vault).expect("no vault to start with");
    let pollers = Arc::new(PeerPollers::default());
    let (nudge_tx, mut nudges) = unbounded_channel();
    let mut watcher = pollers.watcher(nudge_tx, Some("main".into()));
    let repo_ref = format!("{PEER_ID}/{REPO}");
    watcher.watch(&PeerDir {
        peer: &peer.descriptor,
        slug: REPO,
        repo_ref: &repo_ref,
        rel: "",
        runs: false,
    });
    // The peer watches the folder only once the first poll reaches it, which the test cannot
    // see: write again until a nudge comes, up to a deadline.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut nudge = None;
    for n in 0u32.. {
        if nudge.is_some() || Instant::now() > deadline {
            break;
        }
        while nudges.try_recv().is_ok() {}
        std::fs::write(&vault, format!("a new vault {n}")).expect("write the vault");
        let wait = tokio::time::timeout(Duration::from_millis(300), nudges.recv()).await;
        nudge = wait.ok().flatten();
    }
    assert_eq!(nudge, Some((repo_ref, String::new())));
    watcher.leave();
}

/// A main daemon: its sender over a temp store whose peers folder holds `peers`.
pub(super) struct Main {
    _dir: tempfile::TempDir,
    /// Where the test asks this sender for a send now.
    pub(super) now: SendNow,
    stop: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl Main {
    /// Stop the sender and wait for it to end.
    pub(super) async fn stop(self) {
        self.stop.send(true).expect("the sender listens");
        self.task.await.expect("the sender ends");
    }
}

/// The sender of the main daemon `id`, with `storage`, for `peers`.
pub(super) fn start_main(
    id: &str,
    peers: &[&PeerDescriptor],
    storage: Arc<dyn CloudStorage>,
) -> Main {
    let dir = tempfile::tempdir().expect("a temp dir");
    for peer in peers {
        peer::write_descriptor(dir.path(), peer).expect("the peer descriptor");
    }
    let sender = CloudSender {
        storage,
        peers_dir: dir.path().join("peers"),
        daemon_id: id.to_owned(),
        pollers: Arc::new(PeerPollers::default()),
        timing: FAST,
        now: SendNow::default(),
    };
    let now = sender.now.clone();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let task = tokio::spawn(run(sender, shutdown));
    Main {
        _dir: dir,
        now,
        stop,
        task,
    }
}

/// The versions in `storage`, oldest first, as `(file name, parent)`.
pub(super) fn versions(storage: &InMemory) -> Vec<(String, String)> {
    let space = Space::new("vaults").expect("the vaults space");
    let objects = storage.list(&space, "").expect("a list");
    objects
        .into_iter()
        .filter(|o| o.key.as_str().contains("/versions/"))
        .map(|o| {
            let name = o
                .key
                .as_str()
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned();
            let parent = o.meta.get("parent").unwrap_or_default().to_owned();
            (name, parent)
        })
        .collect()
}

/// Whether `holds` becomes true within five seconds.
pub(super) async fn becomes(holds: impl Fn() -> bool) -> bool {
    for _ in 0..250 {
        if holds() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

/// The main daemon whose cloud claim on `peer` holds now.
pub(super) fn holder(peer: &Peer) -> Option<String> {
    crate::main_claim::holder_at(&peer.claim, std::time::SystemTime::now())
}

/// Wait until `main` holds the claim of `peer` and has read its vault list.
pub(super) async fn wait_for_claim(peer: &Peer, main: &str) {
    assert!(
        becomes(|| holder(peer).as_deref() == Some(main)).await,
        "{main} takes the claim"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
}

/// Change the vault of `peer` as its daemon does: its header and vault id stay, its hash changes.
pub(super) fn change_vault(peer: &Peer, extra: &[u8]) {
    let path = peer.project.join(crate::vault::FILE_NAME);
    let mut bytes = std::fs::read(&path).expect("the vault");
    bytes.extend_from_slice(extra);
    std::fs::write(&path, bytes).expect("write the vault");
    super::pending_tests::keep_the_disk(&peer.project, peer.dir.path());
}

/// The state of the one vault of `peer` in its state file; null before the first record.
pub(super) fn peer_state(peer: &Peer) -> serde_json::Value {
    let Ok(text) = std::fs::read_to_string(peer.dir.path().join("cloud-vaults.json")) else {
        return serde_json::Value::Null;
    };
    let states: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let first = states["vaults"]
        .as_object()
        .and_then(|v| v.values().next().cloned());
    first.unwrap_or_default()
}

/// A sender of `MAIN_A` for `peer` that a test steps by hand, the store it reads, and where
/// its sends end.
pub(super) fn stepped_sender(
    peer: &Peer,
    storage: Arc<dyn CloudStorage>,
) -> (tempfile::TempDir, Sends, Inbox) {
    let main_dir = tempfile::tempdir().expect("a temp dir");
    peer::write_descriptor(main_dir.path(), &peer.descriptor).expect("the peer descriptor");
    let sender = CloudSender {
        storage,
        peers_dir: main_dir.path().join("peers"),
        daemon_id: MAIN_A.to_owned(),
        pollers: Arc::new(PeerPollers::default()),
        timing: FAST,
        now: SendNow::default(),
    };
    let (sends, inbox) = Sends::new(sender);
    (main_dir, sends, inbox)
}

/// Send `key` with the stepped `sends`, and wait for the send to end.
pub(super) async fn send_and_wait(sends: &mut Sends, inbox: &mut Inbox, key: VaultKey) {
    sends.send(key);
    let (key, hash) = inbox.done.recv().await.expect("the send ends");
    sends.sent(key, hash);
}

/// How many folders of the peer the stepped sender watches.
fn watched(sends: &Sends) -> Option<usize> {
    sends.peers.get(PEER_ID).map(|p| p.watched.len())
}

/// Wait out a delay in which no send must come.
pub(super) async fn quiet() {
    tokio::time::sleep(Duration::from_millis(600)).await;
}

#[tokio::test]
async fn a_peer_vault_change_sends_one_version_labeled_with_the_peer_host() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let storage = connected();
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    wait_for_claim(&peer, MAIN_A).await;
    change_vault(&peer, b"1");
    // Blocks the test runtime, which runs the sender too: the two writes stay 10 ms apart
    // under load.
    std::thread::sleep(Duration::from_millis(10));
    change_vault(&peer, b"2");
    assert!(
        becomes(|| !versions(&storage).is_empty()).await,
        "a version is sent"
    );
    quiet().await;
    let sent = versions(&storage);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].0.to_lowercase().contains("-peer-host-"), "{sent:?}");
    let space = Space::new("vaults").expect("the vaults space");
    let id = peer_state(&peer)["vault_id"].clone();
    let metas = storage.list(&space, "").expect("a list");
    let meta = metas
        .iter()
        .find(|o| o.key.as_str().ends_with("/meta.json"))
        .expect("a meta.json");
    let meta: serde_json::Value =
        serde_json::from_slice(&storage.get(&space, &meta.key).expect("meta.json")).expect("JSON");
    assert_eq!(meta["origin_host"], "Peer-Host", "{meta} {id}");
    main.stop().await;
}

#[tokio::test]
async fn another_file_change_in_a_peer_checkout_sends_nothing() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let storage = connected();
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    wait_for_claim(&peer, MAIN_A).await;
    std::fs::write(peer.project.join("notes.txt"), b"beside the vault").expect("a file");
    quiet().await;
    assert_eq!(versions(&storage), Vec::new());
    change_vault(&peer, b"1");
    assert!(
        becomes(|| versions(&storage).len() == 1).await,
        "a change of the vault itself is sent"
    );
    main.stop().await;
}

#[tokio::test]
async fn a_peer_with_its_switch_off_gets_no_send() {
    let peer = start_peer(PeerSetup::default()).await;
    let storage = connected();
    let (main_dir, mut sends, _inbox) = stepped_sender(&peer, shared(&storage));
    sends.claim_round().await;
    assert_eq!(holder(&peer).as_deref(), Some(MAIN_A), "the claim is taken");
    assert_eq!(watched(&sends), Some(0), "the peer is not watched");
    sends.stop();
    drop(main_dir);
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    wait_for_claim(&peer, MAIN_A).await;
    change_vault(&peer, b"1");
    quiet().await;
    assert_eq!(versions(&storage), Vec::new());
    main.stop().await;
}

#[tokio::test]
async fn a_peer_with_its_own_connection_is_not_watched() {
    let setup = PeerSetup {
        switch_on: true,
        own_connection: true,
        ..PeerSetup::default()
    };
    let peer = start_peer(setup).await;
    let storage = connected();
    let (main_dir, mut sends, _inbox) = stepped_sender(&peer, shared(&storage));
    sends.claim_round().await;
    assert_eq!(watched(&sends), Some(0), "the peer refused the claim");
    // A peer that gave the claim all the same: its list says it sends by itself.
    sends.claimed(peer.descriptor.clone(), Claimed::Taken).await;
    assert_eq!(watched(&sends), Some(0), "the peer is not watched");
    sends.stop();
    drop(main_dir);
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    quiet().await;
    change_vault(&peer, b"1");
    quiet().await;
    assert_eq!(versions(&storage), Vec::new());
    main.stop().await;
}

#[tokio::test]
async fn the_sent_version_is_recorded_on_the_peer_and_is_the_next_parent() {
    let peer = start_peer(PeerSetup {
        switch_on: true,
        ..PeerSetup::default()
    })
    .await;
    let storage = connected();
    let main = start_main(MAIN_A, &[&peer.descriptor], shared(&storage));
    wait_for_claim(&peer, MAIN_A).await;
    change_vault(&peer, b"1");
    assert!(
        becomes(|| versions(&storage).len() == 1).await,
        "the first send"
    );
    let first = versions(&storage)[0].0.clone();
    assert!(
        becomes(|| peer_state(&peer)["last_version"] == first.as_str()).await,
        "the peer records {first}: {}",
        peer_state(&peer)
    );
    change_vault(&peer, b"2");
    assert!(
        becomes(|| versions(&storage).len() == 2).await,
        "the second send"
    );
    let second = versions(&storage)
        .into_iter()
        .find(|(name, _)| *name != first)
        .expect("a second version");
    assert_eq!(second.1, first, "the parent of {}", second.0);
    main.stop().await;
}
