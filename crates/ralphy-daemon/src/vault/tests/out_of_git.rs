//! The vault stays out of git (ADR-0092 D2, D2a, D2d): the exclude line, one vault per repo
//! for its agent worktrees, and whether git tracks the vault. On temp repos and a temp store.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::checkout::WORKTREES_REL;
use crate::registry;
use crate::vault::{checkout_root, run, run_for_the_cli, VaultVerb, FILE_NAME};

/// The line that keeps the vault file out of git.
const LINE: &str = "/.ralphy.vault";

/// A temp repo with one commit, and a temp daemon store.
struct Repo {
    repo: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Repo {
    fn new() -> Repo {
        let repo = Repo {
            repo: tempfile::tempdir().expect("a temp repo"),
            store: tempfile::tempdir().expect("a temp store"),
        };
        repo.git(&["init", "-q"]);
        std::fs::write(repo.path().join("README.md"), "demo\n").expect("a file");
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo
    }

    fn path(&self) -> &Path {
        self.repo.path()
    }

    fn run(&self, verb: VaultVerb, payload: &Value) -> Value {
        run(verb, self.path(), self.store.path(), payload)
    }

    fn create(&self, password: &str) {
        let payload = json!({ "repo": "demo", "password": password, "confirm": password });
        assert_ok(&self.run(VaultVerb::Create, &payload));
    }

    /// How many lines of the repo's `info/exclude` are the vault line.
    fn exclude_lines(&self) -> usize {
        let path = self.path().join(".git").join("info").join("exclude");
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.lines().filter(|line| line.trim() == LINE).count()
    }

    fn status(&self) -> String {
        let out = self.git_output(&["status", "--porcelain"]);
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn git(&self, args: &[&str]) {
        let out = self.git_output(args);
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn git_output(&self, args: &[&str]) -> std::process::Output {
        let who = ["-c", "user.email=t@e", "-c", "user.name=T"];
        Command::new("git")
            .arg("-C")
            .arg(self.path())
            .args(who)
            .args(args)
            .output()
            .expect("git is on PATH in the test environment")
    }
}

fn assert_ok(reply: &Value) {
    assert_eq!(reply["status"], "ok", "{reply}");
}

#[test]
fn creating_a_vault_adds_the_exclude_line_once() {
    let repo = Repo::new();
    let phrase = "correct-horse-vault-d2-exclude";
    repo.create(phrase);
    assert_eq!(repo.exclude_lines(), 1, "create adds the line");
    let open = json!({ "repo": "demo", "password": phrase });
    assert_ok(&repo.run(VaultVerb::Open, &open));
    assert_eq!(repo.exclude_lines(), 1, "a second open adds nothing");
    assert_eq!(repo.status(), "", "no file of the repo changes");

    let ignoring = Repo::new();
    std::fs::write(ignoring.path().join(".gitignore"), ".ralphy.vault\n").expect("a gitignore");
    ignoring.git(&["add", "-A"]);
    ignoring.git(&["commit", "-q", "-m", "ignore the vault"]);
    ignoring.create("correct-horse-vault-d2-ignored");
    assert_eq!(ignoring.exclude_lines(), 0, "git already ignores the file");
    assert_eq!(ignoring.status(), "", "no file of the repo changes");
}

#[test]
fn the_state_of_a_vault_says_whether_git_tracks_it() {
    let repo = Repo::new();
    repo.create("correct-horse-vault-d2d-tracked");
    assert_eq!(repo.run(VaultVerb::State, &json!({}))["tracked"], false);
    repo.git(&["add", "-f", "--", FILE_NAME]);
    assert_eq!(repo.run(VaultVerb::State, &json!({}))["tracked"], true);
    repo.git(&["rm", "--cached", "-q", "--", FILE_NAME]);
    assert_eq!(repo.run(VaultVerb::State, &json!({}))["tracked"], false);
}

/// The agent worktree `wt-a` of `primary`, made as the daemon finds one: a folder under the
/// worktrees folder with a `.git` pointer file.
fn agent_worktree(primary: &Path) -> PathBuf {
    let worktree = primary.join(WORKTREES_REL).join("wt-a");
    std::fs::create_dir_all(worktree.join("src")).expect("the worktree");
    let pointer = format!(
        "gitdir: {}\n",
        primary.join(".git/worktrees/wt-a").display()
    );
    std::fs::write(worktree.join(".git"), pointer).expect("the worktree's git pointer");
    worktree
}

#[test]
fn a_vault_verb_from_an_agent_worktree_uses_the_vault_of_its_registered_checkout() {
    let primary = tempfile::tempdir().expect("a temp checkout");
    let store = tempfile::tempdir().expect("a temp store");
    let mut repos = registry::RegistryStore::default();
    repos.upsert("owner/demo", &primary.path().to_string_lossy());
    let registry = store.path().join("repos.toml");
    registry::save_to(&repos, &registry).expect("the registry");
    let password = "correct-horse-vault-d2a-worktree";
    let create = json!({ "repo": "owner/demo", "password": password, "confirm": password });
    assert_ok(&run(
        VaultVerb::Create,
        primary.path(),
        store.path(),
        &create,
    ));
    let env = primary.path().join("config").join("app.env");
    std::fs::create_dir_all(env.parent().expect("a folder")).expect("the folder");
    std::fs::write(&env, b"TOKEN=1\n").expect("the file");
    let worktree = agent_worktree(primary.path());

    let cwd = worktree.join("src").to_string_lossy().into_owned();
    let add = json!({ "cwd": cwd, "path": "config/app.env" });
    assert_ok(&run_for_the_cli(
        VaultVerb::Add,
        &registry,
        store.path(),
        &add,
    ));
    let list = json!({ "cwd": cwd });
    let listed = run_for_the_cli(VaultVerb::List, &registry, store.path(), &list);
    assert_ok(&listed);
    assert!(listed.to_string().contains("config/app.env"), "{listed}");
    let listed = run(VaultVerb::List, primary.path(), store.path(), &json!({}));
    assert_eq!(listed["entries"][0]["path"], "config/app.env", "{listed}");
    assert!(
        !worktree.join(FILE_NAME).exists(),
        "no vault in the worktree"
    );

    let named = json!({ "checkout": "wt-a" });
    let root = checkout_root(&registry, "owner/demo", &named).expect("a checkout");
    let canonical = |p: &Path| std::fs::canonicalize(p).expect("the folder is canonical");
    assert_eq!(canonical(&root), canonical(primary.path()));
}
