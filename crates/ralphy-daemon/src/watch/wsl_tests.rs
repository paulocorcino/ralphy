//! The live proof that a repo under WSL's `/mnt/c` hears a change Windows
//! makes. It needs WSL with Windows interop, so it is ignored: the stage check
//! script of issue #1265 runs it from Windows.

use super::*;
use std::path::PathBuf;
use std::process::Command;

const CMD: &str = "/mnt/c/Windows/System32/cmd.exe";

fn stdout_line(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap();
    assert!(out.status.success(), "{program} {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// The Windows temp folder, as a WSL path under `/mnt/c`.
fn windows_temp() -> PathBuf {
    let temp = stdout_line(CMD, &["/c", "echo", "%TEMP%"]);
    PathBuf::from(stdout_line("wslpath", &["-u", &temp]))
}

#[tokio::test]
#[ignore = "needs WSL, Windows interop and a Windows drive at /mnt/c"]
async fn a_windows_write_under_mnt_c_gives_tree_dirty_within_the_poll_period() {
    let dir = tempfile::tempdir_in(windows_temp()).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    assert_eq!(fs_class(&root), FsClass::SendsNone);
    let mgr = WatcherManager::new(MAX_WATCHES);
    let mut rx = mgr.watch("owner/repo", &root, "").unwrap();

    let windows_dir = stdout_line("wslpath", &["-w", root.to_str().unwrap()]);
    let file = format!("{windows_dir}\\from-windows.txt");
    let wrote = Command::new(CMD)
        .current_dir(&root)
        .args(["/c", "type", "nul", ">", &file])
        .status()
        .unwrap();
    assert!(wrote.success(), "cmd.exe could not write {file}");

    let limit = SLOW_DISK_POLL * 2 + DEBOUNCE_TIMEOUT;
    let got = tokio::time::timeout(limit, rx.recv()).await;
    assert_eq!(
        got.ok().and_then(Result::ok),
        Some(("owner/repo".to_owned(), String::new())),
        "no tree.dirty nudge within {limit:?}"
    );
}
