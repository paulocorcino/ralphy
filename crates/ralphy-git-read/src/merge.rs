//! The two sides of a merge conflict: which paths a merge left unmerged, and the bytes of a
//! path at one index stage. Both only read.

use std::path::Path;

use anyhow::{bail, Result};

use super::{changes, run_on, status, Read};

/// The paths a merge left unmerged in `repo`, relative to its root.
pub fn unmerged(repo: &Path) -> Result<Vec<String>> {
    let text = status(repo)?;
    let conflicts = changes(&text).into_iter().filter(|c| c.kind == b'u');
    Ok(conflicts
        .filter_map(|c| c.path.map(str::to_owned))
        .collect())
}

/// The bytes of `path`, relative to the root of `repo`, at the index stage `stage`: 1 is
/// the common base of a merge, 2 is our side and 3 is theirs. A stage the index does not
/// hold is an error.
pub fn index_stage(repo: &Path, path: &str, stage: u8) -> Result<Vec<u8>> {
    if !(1..=3).contains(&stage) {
        bail!("{stage} is not an index stage of a merge");
    }
    let object = format!(":{stage}:{path}");
    let out = run_on(repo, Read::Show, Some(Path::new(&object)))?;
    if !out.status.success() {
        bail!(
            "reading stage {stage} of {path} in {}: {}",
            repo.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use crate::tests::{committed_repo, git};

    #[test]
    fn a_merge_conflict_gives_its_path_and_both_sides() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        committed_repo(dir);
        let who = ["-c", "user.email=t@e", "-c", "user.name=T"];
        let commit = |content: u8, message: &str| {
            std::fs::write(dir.join("v.bin"), [0u8, content]).unwrap();
            git(dir, &["add", "v.bin"]);
            git(dir, &[&who[..], &["commit", "-q", "-m", message]].concat());
        };
        commit(1, "base");
        git(dir, &["checkout", "-q", "-b", "theirs"]);
        commit(3, "theirs");
        git(dir, &["checkout", "-q", "main"]);
        commit(2, "ours");
        assert_eq!(unmerged(dir).unwrap(), Vec::<String>::new());
        let mut merge = Command::new("git");
        let merge = merge
            .arg("-C")
            .arg(dir)
            .args(who)
            .args(["merge", "-q", "theirs"]);
        assert!(
            !merge.output().unwrap().status.success(),
            "the merge has a conflict"
        );
        assert_eq!(unmerged(dir).unwrap(), ["v.bin"]);
        assert_eq!(index_stage(dir, "v.bin", 2).unwrap(), [0, 2]);
        assert_eq!(index_stage(dir, "v.bin", 3).unwrap(), [0, 3]);
        assert!(index_stage(dir, "v.bin", 4).is_err());
        assert!(index_stage(dir, "none.bin", 2).is_err());
    }
}
