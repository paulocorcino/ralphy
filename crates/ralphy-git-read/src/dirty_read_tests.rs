//! `dirty()` on a stat-only change, an untracked file and a content change, and the
//! cheaper read (`diff-index --quiet HEAD` + `ls-files -o`) on the same three cases.

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::dirty;
use super::tests::{git, git_output};

/// A repo on `main` whose one commit holds `a.txt`.
fn repo_with_a_file(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(dir, &["add", "a.txt"]);
    git(
        dir,
        &[
            "-c",
            "user.email=t@e",
            "-c",
            "user.name=T",
            "commit",
            "-q",
            "-m",
            "a",
        ],
    );
}

fn touch_forward(path: &Path) {
    let later = SystemTime::now() + Duration::from_secs(3600);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(later)
        .unwrap();
}

/// The cheaper read, with no index refresh, as the daemon would run it.
fn cheap_dirty(dir: &Path) -> bool {
    let diff = git_output(dir, &["diff-index", "--quiet", "HEAD"]);
    let untracked = git_output(dir, &["ls-files", "-o", "--exclude-standard"]);
    !diff.status.success() || !untracked.stdout.is_empty()
}

#[test]
fn a_stat_only_change_is_not_dirty() {
    let tmp = tempfile::tempdir().unwrap();
    repo_with_a_file(tmp.path());
    touch_forward(&tmp.path().join("a.txt"));
    assert!(
        !dirty(tmp.path()).unwrap(),
        "only the modified time changed"
    );
}

#[test]
fn an_untracked_file_makes_the_repo_dirty() {
    let tmp = tempfile::tempdir().unwrap();
    repo_with_a_file(tmp.path());
    fs::write(tmp.path().join("b.txt"), "b").unwrap();
    assert!(dirty(tmp.path()).unwrap(), "an untracked file is a change");
}

#[test]
fn a_content_change_makes_the_repo_dirty() {
    let tmp = tempfile::tempdir().unwrap();
    repo_with_a_file(tmp.path());
    fs::write(tmp.path().join("a.txt"), "b\n").unwrap();
    assert!(dirty(tmp.path()).unwrap(), "a changed byte is a change");
}

/// The spike: the cheaper read reports a stat-only change as dirty, so `dirty()`
/// keeps `status`. Untracked and content changes agree.
#[test]
fn the_cheaper_read_disagrees_on_a_stat_only_change() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    repo_with_a_file(dir);
    touch_forward(&dir.join("a.txt"));
    assert!(
        cheap_dirty(dir),
        "diff-index reads stale stat data as a change"
    );
    assert!(!dirty(dir).unwrap());

    let tmp = tempfile::tempdir().unwrap();
    repo_with_a_file(tmp.path());
    fs::write(tmp.path().join("b.txt"), "b").unwrap();
    assert!(cheap_dirty(tmp.path()));

    let tmp = tempfile::tempdir().unwrap();
    repo_with_a_file(tmp.path());
    fs::write(tmp.path().join("a.txt"), "b\n").unwrap();
    assert!(cheap_dirty(tmp.path()));
}
