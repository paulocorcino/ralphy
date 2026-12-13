//! The read-only git facts that core, the daemon and the usage scan share:
//! the current head, whether the working tree is dirty, the `origin` URL, the
//! `.git` pointer file of a linked worktree, the repo's `user.email`, whether
//! a path is tracked or ignored, and the two sides of a merge conflict. This
//! crate is their one definition (ADR-0069 D1), and it only reads (D2): every
//! git argv it can build is a `Read`, and `run` refuses one that is not on
//! `READ_ONLY`. It depends on no other Ralphy crate.

use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{bail, Context, Result};
use serde::Serialize;

mod merge;
mod pointer;

pub use merge::{index_stage, unmerged};
pub use pointer::{common_dir, git_dir, pointer_gitdir, pointer_target};

/// What HEAD points at. Detached is a STATE, not a failure: a repo mid-bisect
/// or on a checked-out tag reports it and the UI renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Head {
    Branch { name: String },
    Detached { sha: String },
}

/// Every git command this crate runs. A new read is a new variant, so the D2
/// test sees its argv.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    SymbolicHead,
    ShortSha,
    Status,
    OriginUrl,
    UserEmail,
    Tracked,
    Ignored,
    Show,
}

impl Read {
    #[cfg(test)]
    const ALL: [Read; 8] = [
        Read::SymbolicHead,
        Read::ShortSha,
        Read::Status,
        Read::OriginUrl,
        Read::UserEmail,
        Read::Tracked,
        Read::Ignored,
        Read::Show,
    ];

    fn argv(self) -> &'static [&'static str] {
        match self {
            Read::SymbolicHead => &["symbolic-ref", "--quiet", "--short", "HEAD"],
            Read::ShortSha => &["rev-parse", "--short", "HEAD"],
            Read::Status => &["status", "--porcelain=v2", "-z"],
            Read::OriginUrl => &["remote", "get-url", "origin"],
            Read::UserEmail => &["config", "--get", "user.email"],
            Read::Tracked => &["ls-files", "--error-unmatch", "--"],
            Read::Ignored => &["check-ignore", "-q", "--"],
            Read::Show => &["show", "--no-textconv"],
        }
    }
}

/// The argv prefixes that only read. Prefixes, not bare subcommands:
/// `remote`, `config` and `symbolic-ref` can also write.
const READ_ONLY: &[&[&str]] = &[
    &["symbolic-ref", "--quiet"],
    &["rev-parse"],
    &["status"],
    &["remote", "get-url"],
    &["config", "--get"],
    &["ls-files"],
    &["check-ignore"],
    &["show"],
];

fn is_read_only(argv: &[&str]) -> bool {
    // `symbolic-ref <name> <ref>` writes `<name>` even after `--quiet`: only
    // one positional argument reads.
    if argv.first() == Some(&"symbolic-ref")
        && argv[1..].iter().filter(|a| !a.starts_with('-')).count() != 1
    {
        return false;
    }
    READ_ONLY.iter().any(|prefix| argv.starts_with(prefix))
}

fn run(repo: &Path, read: Read) -> Result<Output> {
    run_on(repo, read, None)
}

/// The one git spawn of this crate. `path` goes after the argv, which ends in `--` when a
/// read takes a path, so a path is never read as an option (`show` takes an object name
/// that starts with `:`). It is never a pattern either:
/// `ls-files` gets literal pathspecs, and `check-ignore` reads a path, not a pathspec, and
/// refuses the literal flag (git 2.50 measured).
fn run_on(repo: &Path, read: Read, path: Option<&Path>) -> Result<Output> {
    let argv = read.argv();
    if !is_read_only(argv) {
        bail!("`git {}` is not a read-only git command", argv.join(" "));
    }
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo).args(argv).args(path);
    if read == Read::Tracked {
        cmd.env("GIT_LITERAL_PATHSPECS", "1");
    }
    // `git status` otherwise refreshes `index`, and that write retriggers the
    // daemon's HEAD watch (ADR-0036 HEAD-watch notes).
    cmd.env("GIT_OPTIONAL_LOCKS", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW`: a console-less daemon child never flashes a window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    SPAWNED.fetch_add(1, Ordering::Relaxed);
    cmd.output()
        .with_context(|| format!("failed to spawn `git {}`", argv.join(" ")))
}

static SPAWNED: AtomicU64 = AtomicU64::new(0);

/// How many git children this process has started or attempted.
pub fn spawned() -> u64 {
    SPAWNED.load(Ordering::Relaxed)
}

/// Trimmed stdout of a successful read, `None` when git failed or printed
/// nothing.
fn stdout_of(repo: &Path, read: Read) -> Option<String> {
    let out = run(repo, read).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// HEAD as a branch name, or the short sha when detached. `symbolic-ref` exits
/// 1 on a detached HEAD, which is the whole discrimination: an unborn branch
/// still resolves here, so a fresh `git init` reports `Branch`. Any other exit
/// (not a repo, a `safe.directory` refusal) is an error.
pub fn head(repo: &Path) -> Result<Head> {
    let out = run(repo, Read::SymbolicHead)?;
    if out.status.success() {
        return Ok(Head::Branch {
            name: String::from_utf8_lossy(&out.stdout).trim().to_owned(),
        });
    }
    if out.status.code() != Some(1) {
        bail!(
            "reading HEAD of {}: {}",
            repo.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let out = run(repo, Read::ShortSha).context("resolving the sha of a detached HEAD")?;
    if !out.status.success() {
        bail!(
            "resolving the sha of a detached HEAD: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(Head::Detached {
        sha: String::from_utf8_lossy(&out.stdout).trim().to_owned(),
    })
}

/// Whether the working tree differs from HEAD, by the change-set rule: a path
/// under the run directory ([`is_run_artifact`]) never counts. `repo` must be
/// the git toplevel, because the rule is anchored at the root.
pub fn dirty(repo: &Path) -> Result<bool> {
    let text = status(repo)?;
    Ok(changes(&text).iter().any(|change| {
        change.path.is_some_and(|p| !is_run_artifact(p))
            || change.original.is_some_and(|p| !is_run_artifact(p))
    }))
}

/// The output of `git status --porcelain=v2 -z` in `repo`.
pub(crate) fn status(repo: &Path) -> Result<String> {
    let out = run(repo, Read::Status)?;
    if !out.status.success() {
        bail!(
            "reading the status of {}: {}",
            repo.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// One record of `git status --porcelain=v2 -z` that carries a change.
pub(crate) struct Change<'a> {
    pub(crate) kind: u8,
    pub(crate) path: Option<&'a str>,
    /// The original path of a rename or a copy.
    pub(crate) original: Option<&'a str>,
}

/// The records of `git status --porcelain=v2 -z` output that carry a change.
pub(crate) fn changes(text: &str) -> Vec<Change<'_>> {
    let mut records = text.split('\0').filter(|t| !t.is_empty());
    let mut found = Vec::new();
    while let Some(record) = records.next() {
        let kind = record.as_bytes().first().copied().unwrap_or_default();
        // The same field counts as the change set in `ralphy-core`: a `2`
        // (rename/copy) record takes the NEXT token as its original path.
        let (path, original) = match kind {
            b'?' => (path_field(record, 2), None),
            b'1' => (path_field(record, 9), None),
            b'2' => (path_field(record, 10), records.next()),
            b'u' => (path_field(record, 11), None),
            // `!` (ignored) and `#` (headers) carry no change.
            _ => continue,
        };
        found.push(Change {
            kind,
            path,
            original,
        });
    }
    found
}

/// The path field of a porcelain-v2 record: everything after the first
/// `count - 1` space-separated fields. Only the path may contain a space.
fn path_field(record: &str, count: usize) -> Option<&str> {
    record
        .splitn(count, ' ')
        .nth(count - 1)
        .filter(|p| !p.is_empty())
}

/// Anchored at the repo root: a nested `docs/.ralphy/x` is a real change, only
/// the run directory itself is scratch.
pub fn is_run_artifact(path: &str) -> bool {
    path.starts_with(".ralphy/") || path.starts_with(".ralphy\\")
}

/// `git remote get-url origin`. `None` when there is no `origin` remote (a
/// local-only repo) or git cannot answer.
pub fn origin_url(repo: &Path) -> Option<String> {
    stdout_of(repo, Read::OriginUrl)
}

/// `git config --get user.email`. `None` when unset or empty.
pub fn user_email(repo: &Path) -> Option<String> {
    stdout_of(repo, Read::UserEmail)
}

/// Whether git tracks `path`, relative to `repo`.
pub fn is_tracked(repo: &Path, path: &Path) -> Result<bool> {
    exit_answer(repo, Read::Tracked, path)
}

/// Whether a `.gitignore` rule of `repo` ignores `path`; git ignores no tracked path.
pub fn is_ignored(repo: &Path, path: &Path) -> Result<bool> {
    exit_answer(repo, Read::Ignored, path)
}

/// A yes-or-no read: exit 0 is yes and exit 1 is no; any other exit is an error.
fn exit_answer(repo: &Path, read: Read, path: &Path) -> Result<bool> {
    let out = run_on(repo, read, Some(path))?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!(
            "`git {}` failed in {}: {}",
            read.argv().join(" "),
            repo.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    }
}

#[cfg(test)]
mod dirty_read_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// `git -C dir args` with no optional locks, as the daemon runs a read.
    pub(super) fn git_output(dir: &Path, args: &[&str]) -> Output {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .output()
            .expect("git is on PATH in the test environment")
    }

    pub(super) fn git(dir: &Path, args: &[&str]) {
        let out = git_output(dir, args);
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A repo on `main` with one empty commit.
    pub(super) fn committed_repo(dir: &Path) {
        git(dir, &["init", "-q", "-b", "main"]);
        git(
            dir,
            &[
                "-c",
                "user.email=t@e",
                "-c",
                "user.name=T",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ],
        );
    }

    #[test]
    fn every_git_spawn_is_counted() {
        let tmp = tempfile::tempdir().unwrap();
        committed_repo(tmp.path());
        let before = spawned();
        head(tmp.path()).unwrap();
        assert_eq!(spawned() - before, 1);
    }

    #[test]
    fn every_read_is_on_the_read_only_list() {
        for r in Read::ALL {
            assert!(
                is_read_only(r.argv()),
                "{r:?} builds a write: {:?}",
                r.argv()
            );
        }
        assert!(!is_read_only(&["config", "user.email", "x"]));
        assert!(!is_read_only(&["remote", "add", "origin", "u"]));
        assert!(!is_read_only(&["checkout", "main"]));
        assert!(!is_read_only(&["symbolic-ref", "HEAD", "refs/heads/x"]));
        assert!(!is_read_only(&[
            "symbolic-ref",
            "--quiet",
            "HEAD",
            "refs/heads/x"
        ]));
    }

    #[test]
    fn head_reports_branch_detached_and_linked_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        committed_repo(&repo);
        assert_eq!(
            head(&repo).unwrap(),
            Head::Branch {
                name: "main".into()
            }
        );

        let wt = tmp.path().join("wt");
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "wt-branch",
                wt.to_str().unwrap(),
            ],
        );
        assert_eq!(
            head(&wt).unwrap(),
            Head::Branch {
                name: "wt-branch".into()
            }
        );

        git(&repo, &["checkout", "-q", "--detach"]);
        match head(&repo).unwrap() {
            Head::Detached { sha } => {
                assert!(sha.len() >= 7, "short sha too short: {sha}");
                assert!(sha.chars().all(|c| c.is_ascii_hexdigit()), "not hex: {sha}");
            }
            other @ Head::Branch { .. } => panic!("expected a detached head, got {other:?}"),
        }
    }

    #[test]
    fn origin_url_and_user_email_read_config() {
        let tmp = tempfile::tempdir().unwrap();
        committed_repo(tmp.path());
        assert_eq!(origin_url(tmp.path()), None);
        git(
            tmp.path(),
            &["remote", "add", "origin", "https://github.com/o/r.git"],
        );
        assert_eq!(
            origin_url(tmp.path()).as_deref(),
            Some("https://github.com/o/r.git")
        );
        git(tmp.path(), &["config", "user.email", "t@example.com"]);
        assert_eq!(user_email(tmp.path()).as_deref(), Some("t@example.com"));
    }

    #[test]
    fn dirty_ignores_the_run_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        committed_repo(dir);
        std::fs::create_dir(dir.join(".ralphy")).unwrap();
        std::fs::write(dir.join(".ralphy").join("x.txt"), "scratch").unwrap();
        assert!(!dirty(dir).unwrap(), "only the run directory changed");

        std::fs::write(dir.join("a.txt"), "a").unwrap();
        assert!(dirty(dir).unwrap(), "an untracked file is a change");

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
        assert!(!dirty(dir).unwrap(), "committed");
        git(dir, &["mv", "a.txt", ".ralphy/a.txt"]);
        assert!(
            dirty(dir).unwrap(),
            "a rename out of the tree into the run directory is a change"
        );
    }

    #[test]
    fn a_path_is_read_literally_not_as_a_pattern() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        git(dir, &["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        std::fs::write(dir.join("[a].txt"), "b").unwrap();
        git(dir, &["add", "a.txt"]);
        assert!(is_tracked(dir, Path::new("a.txt")).unwrap());
        assert!(!is_tracked(dir, Path::new("[a].txt")).unwrap());
    }
}
