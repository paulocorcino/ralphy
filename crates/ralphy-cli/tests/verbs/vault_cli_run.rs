//! `ralphy vault run` against a daemon of its own: the variables the command gets, the mask
//! of its output and its exit code.

use std::process::Stdio;
use std::time::{Duration, Instant};

use super::vault_cli::{child, text, Scene};

#[test]
fn run_masks_every_hidden_value_in_the_child_output() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-run-c21";
    let scene = Scene::with_vault("correct-horse-vault-cli-run-c21");
    scene.save_api(HIDDEN);
    let out = scene.vault(&["run", "--secret", "api", "--", child(), "env"]);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    for stream in [&stdout, &stderr] {
        assert!(stream.contains("API_VALUE=***"), "{stream}");
        assert!(
            stream.contains("API_USER=ana"),
            "a text value is not masked: {stream}"
        );
        assert!(!stream.contains(HIDDEN), "{stream}");
    }
}

#[test]
fn a_value_split_across_two_reads_is_masked() {
    const HIDDEN: &str = "correct-horse-vault-hidden-cli-split-c22";
    let scene = Scene::with_vault("correct-horse-vault-cli-split-c22");
    scene.save_api(HIDDEN);
    let out = scene.vault(&[
        "run",
        "--secret",
        "api",
        "--",
        child(),
        "split",
        "API_VALUE",
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert_eq!(stdout.trim_end(), "***", "{stdout}");
}

#[test]
fn run_with_no_secret_is_refused() {
    let folder = tempfile::tempdir().expect("a temp folder");
    let marker = folder.path().join("ran");
    let marker_arg = marker.to_string_lossy().into_owned();
    let out = crate::support::ralphy_command()
        .args(["vault", "run", "--", child(), "touch", &marker_arg])
        .current_dir(folder.path())
        .env("RALPHY_DAEMON_DIR", folder.path())
        .stdin(Stdio::null())
        .output()
        .expect("spawning ralphy");
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(
        stderr.contains("--secret"),
        "the refusal names --secret: {stderr}"
    );
    assert!(!marker.exists(), "the command ran");
}

#[test]
fn run_returns_the_exit_code_of_the_command() {
    let scene = Scene::with_vault("correct-horse-vault-cli-exit-c24");
    scene.save_api("correct-horse-vault-hidden-cli-exit-c24");
    let out = scene.vault(&["run", "--secret", "api", "--", child(), "exit", "7"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", text(&out.stderr));
}

#[test]
fn run_ends_when_the_command_ends_while_its_child_holds_the_output() {
    let scene = Scene::with_vault("correct-horse-vault-cli-held-c25");
    scene.save_api("correct-horse-vault-hidden-cli-held-c25");
    let folder = tempfile::tempdir().expect("a temp folder");
    let (release, stdout) = (folder.path().join("release"), folder.path().join("stdout"));
    let release_arg = release.to_string_lossy().into_owned();
    let args = [
        "run",
        "--secret",
        "api",
        "--",
        child(),
        "grandchild",
        &release_arg,
    ];
    let started = Instant::now();
    let status = scene
        .command(&scene.checkout.path().join("src"), &args)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&stdout).expect("the output file"))
        .stderr(Stdio::null())
        .status()
        .expect("running ralphy");
    let took = started.elapsed();
    std::fs::write(&release, "").expect("the held process is released");
    assert!(status.success(), "{status}");
    assert!(took < Duration::from_secs(30), "run waited {took:?}");
    let out = std::fs::read_to_string(&stdout).expect("the output reads");
    assert_eq!(out.trim_end(), "the command is done");
}
