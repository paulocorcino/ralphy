//! The `.git` pointer file of a linked worktree and the git directories it names. These read
//! files only; they run no git.

use std::path::{Path, PathBuf};

/// The raw text after `gitdir:` on the first line of `<dir>/.git`, trimmed.
/// git writes this pointer FILE for a linked worktree (and a relative target
/// under `worktree.useRelativePaths`). `None` for a missing file, a `.git`
/// directory, or a first line that is not a `gitdir:` pointer.
pub fn pointer_target(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(".git")).ok()?;
    let target = text.lines().next()?.trim().strip_prefix("gitdir:")?.trim();
    (!target.is_empty()).then(|| target.to_owned())
}

/// The gitdir a `<dir>/.git` pointer file names, joined to `dir` (an absolute
/// target replaces it).
pub fn pointer_gitdir(dir: &Path) -> Option<PathBuf> {
    Some(dir.join(pointer_target(dir)?))
}

/// The git directory of the checkout at `dir`: `<dir>/.git` when that is a
/// directory, else what its pointer file names.
pub fn git_dir(dir: &Path) -> Option<PathBuf> {
    let dot_git = dir.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    pointer_gitdir(dir)
}

/// The shared git directory of `git_dir`: what its `commondir` file names (a
/// linked worktree's gitdir has one), else `git_dir` itself. `None` when
/// `commondir` exists but cannot be read or is empty.
pub fn common_dir(git_dir: &Path) -> Option<PathBuf> {
    let file = git_dir.join("commondir");
    if !file.exists() {
        return Some(git_dir.to_path_buf());
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let target = text.lines().next()?.trim();
    (!target.is_empty()).then(|| git_dir.join(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_file_resolves_with_or_without_space_and_commondir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();

        std::fs::write(dir.join(".git"), "gitdir: ../g\n").unwrap();
        assert_eq!(pointer_target(dir).as_deref(), Some("../g"));
        std::fs::write(dir.join(".git"), "gitdir:../g\r\n").unwrap();
        assert_eq!(pointer_target(dir).as_deref(), Some("../g"));
        assert_eq!(pointer_gitdir(dir), Some(dir.join("../g")));
        assert_eq!(git_dir(dir), Some(dir.join("../g")));

        std::fs::write(dir.join(".git"), "not a pointer\n").unwrap();
        assert_eq!(pointer_target(dir), None);
        assert_eq!(git_dir(dir), None);

        std::fs::remove_file(dir.join(".git")).unwrap();
        std::fs::create_dir(dir.join(".git")).unwrap();
        assert_eq!(pointer_target(dir), None);
        assert_eq!(git_dir(dir), Some(dir.join(".git")));

        let gd = dir.join("g");
        std::fs::create_dir(&gd).unwrap();
        assert_eq!(common_dir(&gd), Some(gd.clone()));
        std::fs::write(gd.join("commondir"), "../..\n").unwrap();
        assert_eq!(common_dir(&gd), Some(gd.join("../..")));
        std::fs::write(gd.join("commondir"), "\n").unwrap();
        assert_eq!(common_dir(&gd), None);
    }
}
