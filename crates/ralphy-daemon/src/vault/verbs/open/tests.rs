use super::*;

/// The names in `dir`, to see that no temporary file is left.
fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("the folder lists")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// A vault that appears after `create` checked for one, as a pull may write it, is kept.
#[test]
fn the_final_write_never_replaces_a_file_that_is_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, b"a vault written by a pull").expect("the other vault");
    let written = write_new(&path, b"a new vault").expect("the write runs");
    assert_eq!(written, Written::AlreadyThere);
    assert_eq!(
        std::fs::read(&path).expect("the vault reads"),
        b"a vault written by a pull"
    );
    assert_eq!(names(dir.path()), [FILE_NAME]);
}
