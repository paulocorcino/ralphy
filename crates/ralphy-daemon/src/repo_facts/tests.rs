use super::*;

/// Make `path` a repo on `main`; the test's own git is not counted.
fn make_repo(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["init", "-q", "-b", "main"])
        .status()
        .expect("git runs");
    assert!(status.success(), "git init failed in the test setup");
}

/// A store of repos `a` and `b`, each a temp git repo.
fn two_repos(dir: &Path) -> RegistryStore {
    let mut store = RegistryStore::default();
    for name in ["a", "b"] {
        let path = dir.join(name);
        make_repo(&path);
        // The read cost of a temp repo under load can pass the limit.
        held::fix_cost(&path, Duration::from_millis(10));
        store.upsert(&format!("owner/{name}"), &path.to_string_lossy());
    }
    store
}

/// The git children one `read_all` of the whole store starts, counted when
/// its reads have ended: a read under load can pass the budget.
async fn git_of_a_read(flight: &Arc<RepoFactsFlight>, store: &RegistryStore) -> u64 {
    let before = ralphy_git_read::spawned();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while read_all(flight, store, &broadcast::channel(1).0)
        .await
        .values()
        .any(|read| !read.current)
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no current read inside 10 s"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    ralphy_git_read::spawned() - before
}

#[tokio::test]
async fn a_head_dirty_nudge_makes_the_next_repos_read_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let store = two_repos(dir.path());
    let flight = new_flight();
    let both = git_of_a_read(&flight, &store).await;
    assert!(both > 0 && both % 2 == 0, "a first read reads both repos");
    assert_eq!(
        git_of_a_read(&flight, &store).await,
        0,
        "kept inside the ttl"
    );

    forget_repo(&flight, "owner/a");
    assert_eq!(
        git_of_a_read(&flight, &store).await,
        both / 2,
        "only repo a"
    );
}

#[tokio::test]
async fn a_registry_change_makes_the_next_repos_read_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let store = two_repos(dir.path());
    let flight = new_flight();
    let both = git_of_a_read(&flight, &store).await;
    assert_eq!(
        git_of_a_read(&flight, &store).await,
        0,
        "kept inside the ttl"
    );

    forget_all(&flight);
    assert_eq!(git_of_a_read(&flight, &store).await, both, "every repo");
}

const SLOW: &str = "owner/slow";

/// A registry at `<dir>/repos.toml` with the one repo `owner/slow`.
fn slow_path(dir: &Path) -> String {
    dir.join("slow").to_string_lossy().into_owned()
}

fn one_slow_repo(dir: &Path) -> (RegistryStore, PathBuf) {
    let path = dir.join("slow");
    make_repo(&path);
    held::fix_cost(&path, Duration::from_millis(400));
    let mut store = RegistryStore::default();
    store.upsert(SLOW, &path.to_string_lossy());
    let registry_path = dir.join("repos.toml");
    crate::registry::save_to(&store, &registry_path).unwrap();
    (store, registry_path)
}

#[tokio::test(start_paused = true)]
async fn an_expensive_repo_is_not_read_on_the_request_path() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = one_slow_repo(dir.path());
    let flight = new_flight();
    seed_a_read_of(&flight, SLOW, &slow_path(dir.path()), 400);
    let git_before = ralphy_git_read::spawned();

    let mut rows = Vec::new();
    for _ in 0..6 {
        let reads = read_all(&flight, &store, &broadcast::channel(1).0).await;
        rows.push(reads.get(SLOW).cloned().expect("a row for the repo"));
        tokio::time::sleep(Duration::from_secs(9)).await;
    }

    assert_eq!(flight.reads_started(), 0, "no read inside 60 s");
    assert_eq!(ralphy_git_read::spawned(), git_before, "no git inside 60 s");
    for row in &rows {
        let facts = row.facts.as_ref().expect("served from the last read");
        assert_eq!(
            facts.head,
            Head::Branch {
                name: "main".to_owned()
            }
        );
        assert_eq!(row.read_ms, Some(400));
    }
    let first = rows.first().expect("the first row");
    assert!(first.current, "the last read is younger than the ttl");
    let last = rows.last().expect("the last row");
    assert!(!last.current, "the last read is older than the ttl");
}

#[tokio::test(start_paused = true)]
async fn an_expensive_repo_is_read_again_by_the_slow_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let (_, registry_path) = one_slow_repo(dir.path());
    let flight = new_flight();
    seed_a_read_of(&flight, SLOW, &slow_path(dir.path()), 400);
    let pushes = broadcast::channel(8).0;
    let mut heard = pushes.subscribe();
    let (_stop, shutdown) = tokio::sync::watch::channel(false);
    let refresh = tokio::spawn(refresh_expensive_repos(
        Arc::downgrade(&flight),
        registry_path,
        pushes,
        shutdown,
    ));

    tokio::time::sleep(Duration::from_secs(59)).await;
    assert_eq!(flight.reads_started(), 0, "no read before the first minute");
    let refreshed = tokio::time::timeout(Duration::from_secs(5), heard.recv()).await;
    refreshed
        .expect("the first refresh ends in time")
        .expect("a push after the first refresh");
    assert_eq!(flight.reads_started(), 1, "one read in the first minute");

    tokio::time::sleep(Duration::from_secs(58)).await;
    assert_eq!(
        flight.reads_started(),
        1,
        "no second read inside the minute"
    );
    let refreshed = tokio::time::timeout(Duration::from_secs(5), heard.recv()).await;
    refreshed
        .expect("the second refresh ends in time")
        .expect("a push after the second refresh");
    assert_eq!(flight.reads_started(), 2, "one read in the second minute");
    refresh.abort();
}

#[tokio::test(start_paused = true)]
async fn the_slow_refresh_ends_at_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let (_, registry_path) = one_slow_repo(dir.path());
    let flight = new_flight();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let refresh = tokio::spawn(refresh_expensive_repos(
        Arc::downgrade(&flight),
        registry_path,
        broadcast::channel(1).0,
        shutdown,
    ));
    stop.send(true).unwrap();
    // Yields, not a timeout: no time passes, so the 60 s sleep cannot end it.
    for _ in 0..100 {
        if refresh.is_finished() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(
        refresh.is_finished(),
        "the refresh ends when shutdown is sent"
    );
    drop(stop);
}

/// Reads repo `id` at `path` once, past any kept read, and waits for the end.
async fn read_once(flight: &Arc<RepoFactsFlight>, id: &str, path: &Path) {
    flight.flight.forget(&id.to_owned());
    let task = start_read(flight, id.to_owned(), path.to_string_lossy().into_owned());
    // A failed read is a result the tests read through the cost.
    if task.await.is_err() {}
}

#[tokio::test]
async fn a_failed_read_records_no_cost() {
    let dir = tempfile::tempdir().unwrap();
    let flight = new_flight();
    read_once(&flight, "owner/gone", &dir.path().join("no-repo-here")).await;
    assert_eq!(flight.read_ms("owner/gone"), None);
}

#[tokio::test]
async fn a_repo_is_expensive_only_after_three_reads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slow");
    make_repo(&path);
    held::fix_cost(&path, Duration::from_millis(400));
    let flight = new_flight();
    for _ in 0..2 {
        read_once(&flight, SLOW, &path).await;
        assert!(!flight.is_expensive(SLOW), "one or two reads say little");
    }
    read_once(&flight, SLOW, &path).await;
    assert!(
        flight.is_expensive(SLOW),
        "three slow reads make it expensive"
    );
}

#[test]
fn the_wait_for_a_blocking_thread_is_not_read_cost() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let (busy, path) = (dir.path().join("busy"), dir.path().join("queued"));
        make_repo(&busy);
        make_repo(&path);
        let flight = new_flight();
        let release = held::hold(&busy);
        let first = start_read(&flight, "owner/busy".into(), busy.to_string_lossy().into());
        // The held read takes the one blocking thread before the second starts.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let queued = start_read(&flight, SLOW.into(), path.to_string_lossy().into());
        tokio::time::sleep(Duration::from_secs(4)).await;
        drop(release);
        assert!(matches!(queued.await, Ok(Ok(_))), "the queued read ends");
        assert!(matches!(first.await, Ok(Ok(_))), "the held read ends");
        let read_ms = flight.read_ms(SLOW).expect("a cost");
        assert!(
            read_ms < 4000,
            "git alone took {read_ms} ms, not the 4 s wait"
        );
    });
}

#[tokio::test]
async fn a_head_nudge_reads_an_expensive_repo_in_the_background() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _) = one_slow_repo(dir.path());
    let pushes = broadcast::channel(8).0;
    let mut heard = pushes.subscribe();
    let flight = flight_pushing_to(&pushes);
    seed_a_read_of(&flight, SLOW, &slow_path(dir.path()), 400);

    forget_repo(&flight, SLOW);
    let heard_push = tokio::time::timeout(Duration::from_secs(10), heard.recv()).await;
    assert_eq!(heard_push.expect("a push in time").unwrap(), Push::Repos);
    assert_eq!(flight.reads_started(), 1, "one background read");
}
