use super::*;

/// A folder with the projects `shop` and, inside it, `shop/inner`.
fn projects() -> (tempfile::TempDir, RegistryStore) {
    let temp = tempfile::tempdir().expect("this test needs a temp dir");
    let mut projects = RegistryStore::default();
    for (repo, folder) in [("acme/shop", "shop"), ("acme/inner", "shop/inner")] {
        let folder = temp.path().join(folder);
        std::fs::create_dir_all(folder.join("deploy")).expect("a folder is made");
        write(&folder.join("deploy/compose.yaml"));
        projects.upsert(repo, &folder.to_string_lossy());
    }
    write(&temp.path().join("compose.yaml"));
    // A text prefix of its path is a project.
    std::fs::create_dir(temp.path().join("shop-old")).expect("a folder is made");
    write(&temp.path().join("shop-old/compose.yaml"));
    (temp, projects)
}

fn write(file: &Path) {
    std::fs::write(file, "services:\n").expect("a file is written");
}

fn of(projects: &RegistryStore, path: &Path) -> Option<(String, String)> {
    let path = path.to_str().expect("a temp path is text").to_owned();
    project_file(projects, &path).map(|file| (file.repo, file.path))
}

#[test]
fn a_file_is_of_the_nearest_project_that_holds_it() {
    let (temp, projects) = projects();
    let rows = [
        ("shop/deploy/compose.yaml", Some("acme/shop")),
        ("shop/inner/deploy/compose.yaml", Some("acme/inner")),
        ("shop/inner/../deploy/compose.yaml", Some("acme/shop")),
        ("compose.yaml", None),
        ("shop/../compose.yaml", None),
        ("shop-old/compose.yaml", None),
        // A folder, and a file that is not there.
        ("shop/deploy", None),
        ("shop/none.yaml", None),
    ];
    for (path, repo) in rows {
        let wanted = repo.map(|repo| (repo.to_owned(), "deploy/compose.yaml".to_owned()));
        assert_eq!(of(&projects, &temp.path().join(path)), wanted, "{path}");
    }
    let file = temp.path().join("shop/deploy/compose.yaml");
    let file = file.to_str().expect("a temp path is text");
    let is_found = |path: &str| project_file(&projects, path).is_some();
    assert!(!is_found(&format!("{file}\n")), "a control character");
    let up = "/deploy/..".repeat(500);
    let long = temp.path().join(format!("shop{up}/deploy/compose.yaml"));
    assert_eq!(of(&projects, &long), None, "it is longer than the cap");
    // Each disk decides if it finds the file by another case: most do on Windows and macOS.
    let case = temp.path().join("shop/DEPLOY/compose.yaml");
    let shop = ("acme/shop".to_owned(), "deploy/compose.yaml".to_owned());
    let wanted = case.exists().then_some(shop);
    assert_eq!(of(&projects, &case), wanted, "the case is that of the disk");
}

#[test]
fn a_path_that_may_be_of_another_computer_is_not_asked_for() {
    let relative = ["compose.yaml", "./compose.yaml", "../compose.yaml", ""];
    for path in relative {
        assert!(!is_on_this_computer(Path::new(path)), "{path}");
    }
    let of_windows = [
        (r"C:\shop\compose.yaml", true),
        (r"\\?\C:\shop\compose.yaml", true),
        (r"\\server\share\compose.yaml", false),
        ("//server/share/compose.yaml", false),
        (r"\\?\UNC\server\share\compose.yaml", false),
        (r"\\.\pipe\x", false),
        (r"C:compose.yaml", false),
        ("/home/me/compose.yaml", false),
    ];
    for (path, is_local) in of_windows {
        let wanted = if cfg!(windows) {
            is_local
        } else {
            path.starts_with('/')
        };
        assert_eq!(is_on_this_computer(Path::new(path)), wanted, "{path}");
    }

    // The same files with a plain path are found, so each of these is refused first.
    let (temp, mut projects) = projects();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    projects.upsert("acme/here", &here.to_string_lossy());
    let is_found = |path: &str| project_file(&projects, path).is_some();
    let relative = here.join("Cargo.toml");
    assert!(is_found(relative.to_str().expect("a path of text")));
    assert!(!is_found("Cargo.toml"), "a relative path");
    if cfg!(windows) {
        let file = temp.path().join(r"shop\deploy\compose.yaml");
        let file = file.to_str().expect("a temp path is text");
        assert!(is_found(file));
        assert!(!is_found(&format!(r"\\.\{file}")), "a path of a device");
    }
}

#[tokio::test]
async fn files_that_are_not_found_in_time_are_none() {
    let compose = || ProjectFile {
        repo: "acme/shop".to_owned(),
        path: "compose.yaml".to_owned(),
    };
    let find = move || Files {
        compose: Some(compose()),
        dockerfile: None,
    };
    let found = found_within(Duration::from_secs(60), find).await;
    assert!(found.compose.is_some(), "a quick disk");
    let (end, held) = std::sync::mpsc::channel::<()>();
    let slow = move || {
        // Until the test ends.
        held.recv().unwrap_or_default();
        find()
    };
    let found = tokio::time::timeout(
        Duration::from_secs(20),
        found_within(Duration::from_millis(50), slow),
    );
    let found = found.await.expect("the limit ends it");
    assert!(found.compose.is_none(), "a slow disk");
    drop(end);
}

#[test]
fn a_dockerfile_is_named_only_when_one_usual_place_has_it() {
    let (temp, projects) = projects();
    let shop = temp.path().join("shop");
    let paths = LabelPaths {
        compose_files: Vec::new(),
        build: Some((shop.to_string_lossy().into_owned(), "deploy".to_owned())),
    };
    let found = || dockerfile(&projects, &paths).map(|file| file.path);
    assert_eq!(found(), None);
    write(&shop.join("deploy/Dockerfile"));
    assert_eq!(found().as_deref(), Some("deploy/Dockerfile"));
    write(&shop.join("Dockerfile"));
    assert_eq!(found(), None, "either can be the one");
}
