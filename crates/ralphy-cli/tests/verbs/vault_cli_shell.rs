//! `ralphy vault shell` against a daemon of its own: the terminal guard, the variables the shell
//! gets, and the opening line. The shell is the helper child: on Windows a copy named
//! `pwsh.exe` first on `PATH`, elsewhere `SHELL`, the rule a new ADE console follows.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use ralphy_pty::{PtyCommand, PtyExit, PtySession, CURSOR_POSITION_REPLY, CURSOR_POSITION_REQUEST};
use serde_json::json;
use tempfile::TempDir;

use super::vault_cli::{assert_ok, child, text, Scene, SLUG};

const DEV_VALUE: &str = "correct-horse-vault-shell-dev-value";

/// The scene with the secret `web` in the profile `dev`: its hidden field is `DEV_ONLY`.
fn scene_with_dev(password: &str) -> Scene {
    let scene = Scene::with_vault(password);
    let field = json!({ "name": "token", "kind": "hidden", "env": "DEV_ONLY", "value": DEV_VALUE });
    let fields = json!([field]);
    let payload = json!({ "repo": SLUG, "secret": "web", "fields": fields, "profiles": ["dev"] });
    assert_ok(&scene.operator("vault.secret.save", &payload));
    scene
}

/// A folder that holds the helper child as the shell, and the variable that makes it the
/// shell: `PATH` with the folder first on Windows, `SHELL` elsewhere.
fn helper_shell() -> (TempDir, (&'static str, PathBuf)) {
    let folder = tempfile::tempdir().expect("a folder for the shell");
    if cfg!(windows) {
        std::fs::copy(child(), folder.path().join("pwsh.exe")).expect("the helper as pwsh.exe");
        let path = std::env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(folder.path().to_path_buf()).chain(std::env::split_paths(&path));
        let joined = std::env::join_paths(dirs).expect("a PATH");
        return (folder, ("PATH", PathBuf::from(joined)));
    }
    (folder, ("SHELL", PathBuf::from(child())))
}

/// Whether the store holds a record of uses.
fn has_a_record_of_uses(store: &Path) -> bool {
    let vaults = std::fs::read_dir(store.join("vaults")).expect("the key store");
    vaults
        .map(|e| e.expect("a key store file").path())
        .any(|p| p.to_string_lossy().ends_with(".uses.jsonl"))
}

/// `ralphy vault shell` under a PTY in a folder of the checkout, with the helper as the shell.
fn shell_in_a_terminal(scene: &Scene) -> String {
    let (_folder, (name, value)) = helper_shell();
    let cmd = PtyCommand::new(env!("CARGO_BIN_EXE_ralphy"))
        .args(["vault", "shell"])
        .cwd(scene.checkout.path().join("src"))
        .env("RALPHY_DAEMON_DIR", scene.store.path())
        .env(name, value)
        .env_remove("RALPHY_DAEMON_TOKEN")
        .env_remove("RALPHY_TELEGRAM_TOKEN")
        .env_remove("RALPHY_EVENTS_TOKEN")
        .size(50, 400);
    let mut session = PtySession::spawn(cmd).expect("ralphy starts in a terminal");
    let output = session.output_channel().expect("the terminal output");
    let (exit, shown) = drain(&mut session, &output, Duration::from_secs(60));
    assert_eq!(exit.map(|e| e.success), Some(true), "{exit:?}: {shown}");
    shown
}

/// The terminal output until ralphy exits and the output is quiet, or `limit` passes,
/// answering the cursor query of the Windows terminal, with its escape sequences removed.
fn drain(
    session: &mut PtySession,
    output: &Receiver<Vec<u8>>,
    limit: Duration,
) -> (Option<PtyExit>, String) {
    let end = Instant::now() + limit;
    let mut bytes = Vec::new();
    let mut exit = None;
    while Instant::now() < end {
        match output.recv_timeout(Duration::from_millis(300)) {
            Ok(chunk) => {
                let query = CURSOR_POSITION_REQUEST;
                if chunk.windows(query.len()).any(|w| w == query) {
                    session
                        .write_all(CURSOR_POSITION_REPLY)
                        .expect("the cursor reply");
                }
                bytes.extend(chunk);
            }
            Err(RecvTimeoutError::Disconnected) => break,
            // The Windows terminal keeps its output open after the child exits.
            Err(RecvTimeoutError::Timeout) if exit.is_some() => break,
            Err(RecvTimeoutError::Timeout) => {
                exit = session.try_wait().expect("the state of ralphy");
            }
        }
    }
    // On Linux the output closes before the exit can be read: wait for it within `limit`.
    while exit.is_none() && Instant::now() < end {
        exit = session.try_wait().expect("the state of ralphy");
        if exit.is_none() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    (exit, without_escapes(&String::from_utf8_lossy(&bytes)))
}

/// `text` without the terminal's escape sequences, and with each end of line as `\n`.
fn without_escapes(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' if chars.peek() == Some(&']') => {
                // An OSC sequence, such as the window title, ends with BEL or ESC \.
                let mut escape = false;
                for c in chars.by_ref() {
                    if c == '\u{7}' || (escape && c == '\\') {
                        break;
                    }
                    escape = c == '\u{1b}';
                }
            }
            '\u{1b}' => {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() || c == '~' {
                        break;
                    }
                }
            }
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

#[test]
fn shell_with_stdin_that_is_not_a_terminal_fails_with_the_advice() {
    let scene = scene_with_dev("correct-horse-vault-cli-shell-c61");
    let (_folder, (name, value)) = helper_shell();
    let out = scene
        .command(&scene.checkout.path().join("src"), &["shell"])
        .env(name, value)
        .stdin(Stdio::piped())
        .output()
        .expect("running ralphy");
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(!out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stderr.contains("ralphy vault run"), "{stderr}");
    assert!(!stdout.contains(DEV_VALUE), "the shell started: {stdout}");
    assert!(
        !has_a_record_of_uses(scene.store.path()),
        "a refused shell is not a use"
    );
}

#[test]
fn shell_on_a_terminal_starts_the_shell_with_the_variables() {
    let scene = scene_with_dev("correct-horse-vault-cli-shell-c62");
    let shown = shell_in_a_terminal(&scene);
    assert!(shown.contains(&format!("DEV_ONLY={DEV_VALUE}")), "{shown}");
    assert!(
        shown.contains(&format!("RALPHY_VAULT={SLUG}/dev")),
        "{shown}"
    );
}

#[test]
fn the_first_line_of_shell_names_the_variables_and_no_value() {
    let scene = scene_with_dev("correct-horse-vault-cli-shell-c63");
    let shown = shell_in_a_terminal(&scene);
    let helper_starts = shown.find(DEV_VALUE).expect("the shell prints the value");
    let before = shown.get(..helper_starts).unwrap_or_default();
    let opening = format!("Vault {SLUG} · profile dev · DEV_ONLY");
    let line = before
        .lines()
        .find(|l| l.contains("Vault "))
        .unwrap_or_default();
    assert_eq!(line.trim_end(), opening, "{shown}");
}
