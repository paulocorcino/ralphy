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
    let case = file.replace("deploy", "DEPLOY");
    assert_eq!(
        is_found(&case),
        cfg!(windows),
        "the case is that of the disk"
    );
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
