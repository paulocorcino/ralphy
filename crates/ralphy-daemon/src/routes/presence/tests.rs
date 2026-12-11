use super::*;
use crate::registry::{self, RegistryStore};

#[tokio::test]
async fn config_observation_pushes_repos_only_for_registered_hash_roots() {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    let peers = dir.path().join("peers");
    let root = dir.path().join("root");
    let linked = dir.path().join("linked");
    let common = dir.path().join("common");
    let control = dir.path().join("control");
    std::fs::create_dir_all(control.join(".git")).unwrap();
    std::fs::write(control.join(".git/config"), "control").unwrap();
    let gitdir = common.join("worktrees/linked");
    std::fs::create_dir_all(&gitdir).unwrap();
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&linked).unwrap();
    std::fs::write(linked.join(".git"), format!("gitdir: {}", gitdir.display())).unwrap();
    std::fs::write(gitdir.join("commondir"), "../..").unwrap();
    let mut registry = RegistryStore::default();
    registry.upsert("path-abc", root.to_str().unwrap());
    registry.upsert("path-def", linked.to_str().unwrap());
    registry.upsert("owner/control", control.to_str().unwrap());
    registry::save_to(&registry, &registry_path).unwrap();
    let (pushes, mut receiver) = broadcast::channel(32);
    let mut last = stamp_stores(&registry_path, &peers).await.unwrap();
    let initial = last.clone();
    std::fs::write(control.join(".git/config"), "changed non-hash config").unwrap();
    assert_eq!(stamp_stores(&registry_path, &peers).await.unwrap(), initial);
    push_changed(&pushes, &last, &last);
    assert_eq!(
        receiver.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    );
    let config = common.join("config");
    for change in [
        "create",
        "replace",
        "remove",
        "restore",
        "missing gitdir",
        "rekey",
    ] {
        match change {
            "create" => std::fs::write(&config, "first").unwrap(),
            "replace" => {
                std::fs::remove_file(&config).unwrap();
                std::fs::write(&config, "replacement config").unwrap();
            }
            "remove" => std::fs::remove_file(&config).unwrap(),
            "restore" => std::fs::write(&config, "restored").unwrap(),
            "missing gitdir" => {
                std::fs::create_dir(root.join(".git")).unwrap();
                std::fs::write(root.join(".git/config"), "newly observed").unwrap();
            }
            "rekey" => {
                for (from, to) in [("path-abc", "owner/root"), ("path-def", "owner/linked")] {
                    let entry = registry.repos.remove(from).unwrap();
                    registry.repos.insert(to.to_owned(), entry);
                }
                registry::save_to(&registry, &registry_path).unwrap();
            }
            _ => unreachable!(),
        }
        let now = stamp_stores(&registry_path, &peers).await.unwrap();
        push_changed(&pushes, &last, &now);
        assert_eq!(receiver.try_recv(), Ok(Push::Repos), "{change}");
        assert_eq!(
            receiver.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        );
        last = now;
    }
    assert_ne!(initial, last);
    std::fs::write(&config, "non-hash change").unwrap();
    std::fs::write(root.join(".git/config"), "also no longer observed").unwrap();
    let now = stamp_stores(&registry_path, &peers).await.unwrap();
    push_changed(&pushes, &last, &now);
    assert_eq!(now, last);
    assert_eq!(
        receiver.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    );
    std::fs::create_dir(&peers).unwrap();
    let now = stamp_stores(&registry_path, &peers).await.unwrap();
    push_changed(&pushes, &last, &now);
    assert_eq!(receiver.try_recv(), Ok(Push::Peers));
}

#[tokio::test]
async fn config_is_not_watched_once_the_project_identity_is_a_forge_slug() {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    let peers = dir.path().join("peers");
    let root = dir.path().join("root");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/config"), "first").unwrap();
    let mut registry = RegistryStore::default();
    registry.upsert("path-abc", root.to_str().unwrap());
    registry.repos.get_mut("path-abc").unwrap().project = Some("o/r".to_owned());
    registry::save_to(&registry, &registry_path).unwrap();
    let before = stamp_stores(&registry_path, &peers).await.unwrap();
    std::fs::write(root.join(".git/config"), "a changed config").unwrap();
    assert_eq!(stamp_stores(&registry_path, &peers).await.unwrap(), before);
}

#[tokio::test]
async fn a_registry_change_forgets_the_repo_facts_before_repos_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let registry_path = dir.path().join("repos.toml");
    let flight = crate::repo_facts::flight_keeping_a_read_of("owner/kept").await;
    assert_eq!(flight.reads_started(), 1);
    let (pushes, mut receiver) = broadcast::channel(8);
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let watching = tokio::spawn(watch_stores(
        registry_path.clone(),
        dir.path().join("peers"),
        pushes,
        Arc::clone(&flight),
        shutdown,
    ));
    // The first stamp is taken on the watcher's own task, so write until one differs.
    let mut heard_repos_dirty = false;
    for attempt in 0..4 {
        let mut changed = RegistryStore::default();
        changed.upsert(&format!("owner/r{attempt}"), "somewhere");
        registry::save_to(&changed, &registry_path).unwrap();
        let heard = tokio::time::timeout(STORE_STAMP_EVERY * 2, receiver.recv()).await;
        if matches!(heard, Ok(Ok(Push::Repos))) {
            heard_repos_dirty = true;
            break;
        }
    }
    assert!(heard_repos_dirty, "a registry change pushes repos.dirty");
    crate::repo_facts::read_again_of(&flight, "owner/kept").await;
    assert_eq!(flight.reads_started(), 2, "the push came after the forget");
    stop.send(true).unwrap();
    watching.await.unwrap();
}
