//! `/api/repos` and `/api/fleet` share one git read of each repo, counted by
//! `ralphy_git_read::spawned()`. nextest runs each test in its own process, so
//! the count is exact here.

use super::*;
use crate::repo_facts::REPO_FACTS_TTL;

/// Make `dir` a repo on `main`; the test's own git is not counted by `spawned()`.
fn make_repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["init", "-q", "-b", "main"])
        .status()
        .expect("git runs (CI and the build machine have git)");
    assert!(status.success(), "git init failed in the test setup");
    // The read cost of a temp repo under load can pass the limit.
    repo_facts::held::fix_cost(dir, Duration::from_millis(10));
}

/// A registry at `<dir>/repos.toml` with one entry per `(slug, folder)`.
fn registry_of(dir: &Path, repos: &[(&str, &str)]) -> PathBuf {
    let registry_path = dir.join("repos.toml");
    let mut store = registry::RegistryStore::default();
    for (slug, folder) in repos {
        store.upsert(slug, &dir.join(folder).to_string_lossy());
    }
    registry::save_to(&store, &registry_path).unwrap();
    registry_path
}

/// Two repos, `owner/a` and `owner/b`, registered in a temp store.
fn two_repos(dir: &Path) -> PathBuf {
    make_repo(&dir.join("a"));
    make_repo(&dir.join("b"));
    registry_of(dir, &[("owner/a", "a"), ("owner/b", "b")])
}

async fn call(app: Router, uri: &str) -> serde_json::Value {
    let res = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{uri}");
    serde_json::from_str(&body_text(res).await).unwrap()
}

/// The git children `uri` starts on `app`, counted when its reads have ended.
async fn git_of(app: &Router, uri: &str) -> u64 {
    let before = ralphy_git_read::spawned();
    if uri == "/api/repos" {
        repos_when_current(app).await;
    } else {
        call(app.clone(), uri).await;
    }
    ralphy_git_read::spawned() - before
}

#[tokio::test]
async fn five_callers_of_repos_and_fleet_start_the_git_of_one() {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = two_repos(dir.path());
    let one = git_of(&fleet_router(registry_path.clone()), "/api/repos").await;
    assert!(one > 0, "one /api/repos call reads git");

    let app = fleet_router(registry_path);
    let before = ralphy_git_read::spawned();
    let calls = (0..5)
        .flat_map(|_| ["/api/repos", "/api/fleet"])
        .map(|uri| call(app.clone(), uri));
    futures_util::future::join_all(calls).await;
    repos_when_current(&app).await;
    assert_eq!(ralphy_git_read::spawned() - before, one);

    let fleet = call(app, "/api/fleet").await;
    let branches: Vec<_> = fleet["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["branch"].clone())
        .collect();
    assert_eq!(branches, ["main", "main"], "a kept read gives the branch");
}

#[tokio::test]
async fn fleet_with_no_peers_starts_no_git() {
    let dir = tempfile::tempdir().unwrap();
    let app = fleet_router(two_repos(dir.path()));
    assert_eq!(git_of(&app, "/api/fleet").await, 0);
}

#[tokio::test]
async fn a_repos_read_after_the_ttl_runs_git_again() {
    let dir = tempfile::tempdir().unwrap();
    let app = fleet_router(two_repos(dir.path()));
    let first = git_of(&app, "/api/repos").await;
    assert!(first > 0, "the first read runs git");
    assert_eq!(git_of(&app, "/api/repos").await, 0, "inside the ttl");
    tokio::time::sleep(REPO_FACTS_TTL + Duration::from_millis(200)).await;
    assert_eq!(git_of(&app, "/api/repos").await, first, "after the ttl");
}

#[tokio::test]
async fn a_failed_repo_facts_read_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let app = fleet_router(registry_of(dir.path(), &[("owner/gone", "gone")]));
    let gone = call(app.clone(), "/api/repos").await;
    assert_eq!(gone[0]["dirty"], false);
    assert!(gone[0]["head"].is_null(), "no head: {gone}");

    make_repo(&dir.path().join("gone"));
    let back: serde_json::Value = serde_json::from_str(&repos_when_current(&app).await).unwrap();
    assert_eq!(back[0]["head"]["kind"], "branch", "read again: {back}");
    assert_eq!(back[0]["head"]["name"], "main");
}
