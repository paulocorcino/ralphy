use super::*;

/// A folder with the home folder of a person and its store, and a folder for temporary files.
struct Computer(tempfile::TempDir);

impl Computer {
    fn new() -> Computer {
        let computer = Computer(tempfile::tempdir().unwrap());
        std::fs::create_dir_all(computer.store()).unwrap();
        std::fs::create_dir_all(computer.of_a_test()).unwrap();
        computer
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn home(&self) -> PathBuf {
        self.at("home/ana")
    }

    fn store(&self) -> PathBuf {
        self.at("home/ana/.ralphy")
    }

    fn temporary(&self) -> PathBuf {
        self.at("temporary")
    }

    fn of_a_test(&self) -> PathBuf {
        self.at("temporary/a test/store")
    }

    fn holds(&self, folder: &Path, store: &Path) -> bool {
        one_holds(&[folder.to_path_buf()], store, &self.home())
    }
}

#[test]
fn the_store_of_a_person_is_never_temporary() {
    let computer = Computer::new();
    let of_a_test = computer.of_a_test();
    for store in [&of_a_test, &computer.temporary().join("not yet")] {
        assert!(computer.holds(&computer.temporary(), store), "{store:?}");
    }
    assert!(!computer.holds(&computer.temporary(), &computer.store()));

    // The home folder itself, and each folder above it up to the root.
    let home = computer.home();
    let mut looked_at = 0;
    for folder in home.ancestors() {
        assert!(!computer.holds(folder, &computer.store()), "{folder:?}");
        assert!(!computer.holds(folder, &of_a_test), "{folder:?}");
        looked_at += 1;
    }
    assert!(looked_at > 3);
    // One that does not count does not hide the other one.
    let both = [computer.home(), computer.temporary()];
    assert!(one_holds(&both, &of_a_test, &computer.home()));

    // A root, for a person whose home folder is on another drive.
    let root = home.ancestors().last().unwrap();
    assert!(!one_holds(
        &[root.to_path_buf()],
        &computer.store(),
        Path::new("elsewhere")
    ));
    // `TMPDIR` can be empty or have no root.
    for name in ["", "home"] {
        assert!(!computer.holds(Path::new(name), Path::new("home/store")));
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_followed_to_the_folder_it_names() {
    let computer = Computer::new();
    let link = |name: &str, to: &Path| {
        let link = computer.at(name);
        std::os::unix::fs::symlink(to, &link).unwrap();
        link
    };
    let of_a_test = computer.of_a_test();
    let to_temporary = link("to temporary", &computer.temporary());
    assert!(computer.holds(&to_temporary, &of_a_test));
    assert!(computer.holds(&to_temporary, &to_temporary.join("not yet")));
    assert!(computer.holds(&computer.temporary(), &link("to a test", &of_a_test)));

    // A temporary folder that is a link to a home folder, or to the root.
    let to_homes = link("to homes", &computer.at("home"));
    assert!(!computer.holds(&to_homes, &computer.store()));
    assert!(!computer.holds(&to_homes, &to_homes.join("ana/.ralphy")));
    let to_root = link("to root", Path::new("/"));
    let elsewhere = Path::new("elsewhere");
    assert!(!one_holds(&[to_root], &computer.store(), elsewhere));
    // A link in the temporary folder to the store of the person.
    let to_store = link("temporary/to the store", &computer.store());
    assert!(!computer.holds(&computer.temporary(), &to_store));
}
