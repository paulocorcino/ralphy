use std::path::Path;

pub(crate) use super::win::Dacl;

pub(crate) fn read_dacl(path: &Path) -> Dacl {
    super::win::read_dacl(path).expect("reading the DACL")
}

/// The written file carries the owner-only DACL, a rewrite keeps it, and
/// no temporary file is left beside it.
#[test]
fn write_owner_only_is_protected() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    super::create_owner_only_dir(&store).unwrap();
    let path = store.join("secret.toml");
    let mut seen = None;
    super::write_owner_only_probed(&path, b"one", |tmp| seen = Some(read_dacl(tmp))).unwrap();
    let owner_only = Dacl {
        protected: true,
        ace_count: 1,
        first_is_user_full_access: true,
    };
    assert_eq!(seen, Some(owner_only), "the empty temporary file");
    super::write_owner_only(&path, b"two").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"two");
    assert!(super::is_owner_only(&path).unwrap());
    let plain = store.join("plain.txt");
    std::fs::write(&plain, "x").unwrap();
    assert!(!super::is_owner_only(&plain).unwrap());
    let names: Vec<String> = std::fs::read_dir(&store)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!names.iter().any(|n| n.contains(".tmp-")), "{names:?}");
}

/// The file exists owner-only from the instant it is created, with no later
/// step: another user can never open it under the inherited DACL.
#[test]
fn an_owner_only_file_is_created_with_its_dacl() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.toml");
    let file = super::create_owner_only_file(&path, super::READ_WRITE).unwrap();
    assert!(super::is_owner_only(&path).unwrap());
    drop(file);
    let again = super::create_owner_only_file(&path, super::READ_WRITE).unwrap_err();
    assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);
}

#[test]
fn daemon_files_are_owner_only_with_inheritance_removed() {
    let dir = tempfile::tempdir().unwrap();

    let control = dir.path().join("plain.txt");
    std::fs::write(&control, "x").unwrap();
    assert!(
        !read_dacl(&control).protected,
        "a plain write inherits its folder's ACL, so the reader can tell the two apart"
    );

    let token = dir.path().join("daemon-token");
    crate::auth::save_token_to("tok", &token).unwrap();
    let repos = dir.path().join("repos.toml");
    crate::registry::save_to(&crate::registry::RegistryStore::default(), &repos).unwrap();
    let identity = dir.path().join("daemon.toml");
    crate::identity::save_to(
        &crate::identity::Identity {
            id: ulid::Ulid::nil(),
            name: "anvil".into(),
            avatar: "🐙".into(),
        },
        &identity,
    )
    .unwrap();

    for file in [&token, &repos, &identity] {
        assert_eq!(
            read_dacl(file),
            Dacl {
                protected: true,
                ace_count: 1,
                first_is_user_full_access: true,
            },
            "{} must grant the current user only, with inheritance removed",
            file.display()
        );
    }
}

/// `FILE_SHARE_READ` only: the handle refuses a rename over the file, as an indexer's does.
const SHARE_READ: u32 = 1;

#[test]
fn a_write_refused_for_a_moment_by_another_handle_is_tried_again() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join("secret.toml");
    std::fs::write(&path, b"one").expect("the old file");
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(&path)
        .expect("a handle that refuses a rename");
    let holder = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(40));
        drop(held);
    });
    super::write_owner_only(&path, b"two").expect("it writes");
    holder.join().expect("the holder ends");
    assert_eq!(std::fs::read(&path).expect("it reads"), b"two");
}
