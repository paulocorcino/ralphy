use std::process::{Command, Output};

use super::*;

/// A repo with one commit beside an empty bare repo, in a temp folder.
struct Lab {
    dir: tempfile::TempDir,
}

impl Lab {
    fn new() -> Self {
        let lab = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir(lab.repo()).unwrap();
        lab.ok(&["init", "-q", "--bare", "../bare.git"]);
        lab.ok(&["init", "-q"]);
        lab.ok(&["commit", "-q", "--allow-empty", "-m", "x"]);
        lab
    }

    fn repo(&self) -> std::path::PathBuf {
        self.dir.path().join("w")
    }

    fn git(&self, block: Option<&str>, args: &[&str]) -> Output {
        let mut cmd = Command::new("git");
        cmd.current_dir(self.repo())
            .args(args)
            .env_remove(PUSH_BLOCK_ENV)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com");
        if let Some(block) = block {
            cmd.env(PUSH_BLOCK_ENV, block);
        }
        cmd.output().unwrap()
    }

    fn ok(&self, args: &[&str]) {
        let out = self.git(None, args);
        assert!(out.status.success(), "{args:?}: {out:?}");
    }

    /// What git says on a push to `to` with the block of this repo on.
    fn blocked_push(&self, to: &str) -> String {
        let block = push_block(&self.repo(), None).unwrap();
        let out = self.git(Some(&block), &["push", to, REF]);
        assert!(!out.status.success(), "{to} passed");
        String::from_utf8_lossy(&out.stderr).into_owned()
    }
}

const REF: &str = "HEAD:refs/heads/a";

/// Every address of another machine is stopped before git opens a connection,
/// also where the operator's own rule would send the push elsewhere.
#[test]
fn a_push_to_another_machine_stops_before_the_network() {
    let lab = Lab::new();
    for (name, url) in [
        ("web", "https://h.invalid/o/r.git"),
        ("alias", "work-host:o/r.git"),
        ("both", "https://h.invalid/o/fetch.git"),
    ] {
        lab.ok(&["remote", "add", name, url]);
    }
    let push_only = "https://h.invalid/o/push.git";
    lab.ok(&["remote", "set-url", "--push", "both", push_only]);
    lab.ok(&[
        "config",
        "url.https://other.invalid/.pushInsteadOf",
        "https://h.invalid/",
    ]);
    for to in ["web", "alias", "both", "ssh://git@h.invalid/o/r.git"] {
        let said = lab.blocked_push(to);
        assert!(said.contains("ralphy-blocks-agent-push"), "{to}: {said}");
    }
}

/// A project's own tests push to a folder, and a fetch keeps its address.
#[test]
fn a_local_push_and_a_fetch_keep_working() {
    let lab = Lab::new();
    lab.ok(&["remote", "add", "local", "../bare.git"]);
    let same = "https://h.invalid/o/r.git";
    lab.ok(&["remote", "add", "web", same]);
    lab.ok(&["remote", "set-url", "--push", "web", same]);
    let block = push_block(&lab.repo(), None).unwrap();
    let out = lab.git(Some(&block), &["push", "-q", "local", REF]);
    assert!(out.status.success(), "{out:?}");
    let url = lab.git(Some(&block), &["ls-remote", "--get-url", "web"]);
    assert_eq!(String::from_utf8_lossy(&url.stdout).trim(), same);
}

#[test]
fn an_address_is_on_this_machine_or_not() {
    for url in ["../bare.git", "/srv/x:y.git", "file:///srv/r.git", "origin"] {
        assert!(!leaves_this_machine(url), "{url}");
    }
    for url in ["https://h/r", "git@h:o/r", "work-host:o/r", "ssh://h/r"] {
        assert!(leaves_this_machine(url), "{url}");
    }
    assert_eq!(leaves_this_machine("c:/srv/r.git"), !cfg!(windows));
}

/// The block joins the settings a parent passed with `git -c`, and leaves them
/// when it goes.
#[test]
fn the_settings_of_the_parent_stay() {
    let parent = r"'user.name=it'\''s me' 'core.editor'='a b'";
    let remotes = [Address::Fetch("https://h.invalid/o/it's.git".to_owned())];
    let value = block_value(&remotes, Some(parent));
    assert!(value.starts_with(parent), "{value}");
    assert_eq!(without_push_block(&value).as_deref(), Some(parent));
    assert_eq!(without_push_block(&block_value(&remotes, None)), None);
}
