use super::*;

fn ls_files(dir: &Path, path: &str) -> String {
    git(dir, &["ls-files", "--", path]).unwrap()
}

#[test]
fn untrack_takes_a_committed_file_out_of_the_index_and_keeps_it_on_disk() {
    let dir = init_repo("untrack-committed");
    commit_file(&dir, "app.env", "TOKEN=1\n", "add the env");

    assert_eq!(
        untrack(&dir, &p("app.env")).unwrap(),
        UntrackOutcome::Untracked { paths: 1 }
    );
    assert_eq!(ls_files(&dir, "app.env"), "", "git no longer tracks it");
    assert_eq!(
        std::fs::read_to_string(dir.join("app.env")).unwrap(),
        "TOKEN=1\n",
        "the file stays on disk"
    );
    assert_eq!(
        ls_files(&dir, "never-touched.txt"),
        "never-touched.txt",
        "only the named path leaves the index"
    );

    remove_scratch(&dir);
}

#[test]
fn untrack_refuses_a_file_git_does_not_track() {
    let dir = init_repo("untrack-loose");
    std::fs::write(dir.join("loose.env"), "A=1\n").unwrap();

    let outcome = untrack(&dir, &p("loose.env")).unwrap();
    assert_eq!(
        outcome,
        UntrackOutcome::NotTracked {
            path: "loose.env".to_owned()
        }
    );
    assert!(outcome.reason().is_some_and(|r| r.contains("loose.env")));
    assert!(dir.join("loose.env").is_file());

    remove_scratch(&dir);
}

#[test]
fn untrack_reads_a_name_with_glob_characters_literally() {
    let dir = init_repo("untrack-literal");
    commit_file(&dir, "[a].env", "A=1\n", "add the bracket file");
    commit_file(&dir, "a.env", "A=2\n", "add the plain file");

    assert_eq!(
        untrack(&dir, &p("[a].env")).unwrap(),
        UntrackOutcome::Untracked { paths: 1 }
    );
    assert_eq!(
        ls_files(&dir, "a.env"),
        "a.env",
        "the glob matched nothing else"
    );

    remove_scratch(&dir);
}
