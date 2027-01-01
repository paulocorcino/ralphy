use super::*;
use std::io::{Read, Write};
use std::thread;
use std::time::{Duration, Instant};

const COMMIT_PROMPT: &str = "\
You are in a git repository with a staged file. Commit it with git. The message has the \
subject line `Probe commit`, an empty line, and a body of two lines: `first body line` \
and `second body line`. After the commit succeeds, stop.";

/// A hook in PowerShell syntax that leaves a file and allows the command. With
/// `failClosed`, a hook that cannot run blocks the command.
const HOOKS: &str = r#"{"version": 1, "hooks": {"beforeShellExecution": [{
  "command": "Set-Content hook-ran.txt yes; Write-Output '{\"permission\": \"allow\"}'",
  "failClosed": true
}]}}"#;

fn git(repo: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .current_dir(repo)
        .args(args)
        .status()
        .expect("git must be on PATH")
        .success();
    assert!(ok, "git {args:?} failed");
}

/// Run `cmd` to completion (180s watchdog), feeding the prompt on stdin and
/// returning stdout+stderr combined — the stream the fold and this probe read.
fn run_capture(mut cmd: Command, prompt: &str) -> String {
    let mut child = cmd.spawn().expect("spawn cursor-agent");
    let pid = child.id();
    {
        let mut stdin = child.stdin.take().expect("piped stdin");
        stdin.write_all(prompt.as_bytes()).expect("write prompt");
    } // drop closes stdin → cursor's print mode processes the turn
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    let ho = thread::spawn(move || {
        let mut s = String::new();
        // A read error leaves the partial output, which the test prints.
        if let Err(e) = out.read_to_string(&mut s) {
            tracing::debug!("stdout read stopped: {e}");
        }
        s
    });
    let he = thread::spawn(move || {
        let mut s = String::new();
        // A read error leaves the partial output, which the test prints.
        if let Err(e) = err.read_to_string(&mut s) {
            tracing::debug!("stderr read stopped: {e}");
        }
        s
    });
    let start = Instant::now();
    loop {
        if child.try_wait().expect("try_wait").is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(180) {
            ralphy_proc_util::kill_tree_by_pid(pid);
            // The process tree was killed; a failed wait only delays the reap.
            if let Err(e) = child.wait() {
                tracing::debug!("wait after the tree kill failed: {e}");
            }
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    format!(
        "{}\n{}",
        ho.join().unwrap_or_default(),
        he.join().unwrap_or_default()
    )
}

/// Prepare a throwaway repo with one staged file and the indexing opt-out the
/// runner would write, returning `(repo, scratch_config_dir)`.
fn lab_repo() -> (tempfile::TempDir, tempfile::TempDir) {
    let repo = tempfile::tempdir().expect("tempdir");
    git(repo.path(), &["init", "-q"]);
    git(repo.path(), &["config", "user.email", "probe@ralphy.test"]);
    git(repo.path(), &["config", "user.name", "ralphy probe"]);
    std::fs::write(repo.path().join("README.md"), "probe\n").expect("write file");
    // Opt out of the codebase upload exactly as the D6 gate does.
    std::fs::write(repo.path().join(".cursorindexingignore"), "*\n").expect("opt-out");
    git(repo.path(), &["add", "-A"]);
    let cfg = tempfile::tempdir().expect("config tempdir");
    (repo, cfg)
}

fn head_message(repo: &Path) -> String {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["log", "-1", "--pretty=%B"])
        .output()
        .expect("git log");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
#[ignore = "e2e: spawns real cursor-agent, needs a logged-in Cursor + network"]
fn cursor_runs_its_hooks_and_lands_a_multi_line_commit() {
    let (repo, cfg) = lab_repo();
    let dot_cursor = repo.path().join(".cursor");
    std::fs::create_dir(&dot_cursor).expect("create .cursor");
    std::fs::write(dot_cursor.join("hooks.json"), HOOKS).expect("write the hook");

    let cmd = build_cursor_command(&mint_session_id(), None, repo.path(), cfg.path());
    let stream = run_capture(cmd, COMMIT_PROMPT);

    assert!(
        repo.path().join("hook-ran.txt").is_file(),
        "the hook did not run; stream:\n{stream}"
    );
    let msg = head_message(repo.path());
    assert!(
        msg.contains("Probe commit\n\nfirst body line\nsecond body line"),
        "HEAD message:\n{msg}\nstream:\n{stream}"
    );
}
