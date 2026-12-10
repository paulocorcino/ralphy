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

/// A `.gitattributes` with bytes that are not UTF-8 and no final newline keeps every byte;
/// the line is added after them.
#[test]
fn the_attributes_line_is_added_after_every_byte_of_the_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join(".gitattributes");
    let old: &[u8] = b"*.png binary\n# na\xefve \xff\n*.txt text";
    std::fs::write(&path, old).expect("the old .gitattributes");
    let reply = attributes(dir.path()).expect("the line is added");
    assert_eq!(reply["gitattributes"], true);
    let mut expected = old.to_vec();
    expected.extend_from_slice(b"\n.ralphy.vault binary\n");
    assert_eq!(std::fs::read(&path).expect("the file reads"), expected);
}
