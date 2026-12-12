use futures_util::FutureExt;

use super::*;
use crate::mux::Out;
use crate::routes::ws_tree::frame::Verb;

const SLUG: &str = "owner/repo";

fn host(root: &Path, watchers: &Arc<watch::WatcherManager>) -> (TreeHost, PathBuf) {
    let registry_path = root.join("repos.toml");
    let mut store = registry::RegistryStore::default();
    store.upsert(SLUG, &root.to_string_lossy());
    registry::save_to(&store, &registry_path).expect("save the registry");
    let host = TreeHost {
        watchers: Arc::clone(watchers),
        peer_pollers: Arc::default(),
        registry_path: registry_path.clone(),
        peers_dir: root.join("peers"),
        daemon_id: None,
        repo_facts: crate::repo_facts::new_flight(),
    };
    (host, registry_path)
}

fn request(rel: &str) -> Request {
    Request {
        verb: Verb::Watch,
        repo_ref: SLUG.to_owned(),
        rel: rel.to_owned(),
        alias: None,
        checkout: None,
    }
}

/// A setup whose connection is gone before it returns is dropped unadopted.
#[tokio::test]
async fn a_setup_dropped_before_adoption_releases_its_watches() {
    let dir = tempfile::tempdir().expect("tempdir");
    let watchers = Arc::new(watch::WatcherManager::new(watch::MAX_WATCHES));
    let (_host, registry_path) = host(dir.path(), &watchers);

    let opened = open_local_watches(&watchers, &registry_path, SLUG, &request(""), &[]);
    assert_eq!(watchers.watch_refcount(SLUG, ""), 1, "the setup took it");
    drop(opened);

    assert_eq!(
        watchers.watch_refcount(SLUG, ""),
        0,
        "an unadopted setup must release what it took"
    );
}

/// Head watch of two dirs: the first fails, so the report of the failure waits
/// for room, and the connection is aborted there. The second dir was opened
/// and not yet adopted: it must still be released.
#[tokio::test]
async fn an_abort_while_a_failure_is_reported_releases_the_dirs_not_adopted() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("second")).expect("mkdir");
    let watchers = Arc::new(watch::WatcherManager::new(watch::MAX_WATCHES));
    let (host, _) = host(dir.path(), &watchers);
    let rx = watchers
        .watch(SLUG, dir.path(), "second")
        .expect("watch the second dir");
    let opened = Opened {
        watchers: Arc::clone(&watchers),
        repo: SLUG.to_owned(),
        items: vec![
            ("first".to_owned(), Some(Err("no such dir".to_owned()))),
            ("second".to_owned(), Some(Ok(rx))),
        ],
    };
    let (out, _unread) = ChannelSender::unread(1);
    out.put(Out::Frame(vec![0])).await.expect("fill the queue");
    let (nudge_tx, _nudge_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut conn = TreeConn::new(host, nudge_tx, out);
    let mut req = request("first");
    req.verb = Verb::HeadWatch;

    let parked = conn.adopt_all(SLUG, opened, &req).now_or_never();
    assert!(parked.is_none(), "the failure report waits for room");

    assert_eq!(
        watchers.watch_refcount(SLUG, "second"),
        0,
        "an aborted adoption must release the dirs it did not reach"
    );
}
