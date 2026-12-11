use std::path::Path;

use super::Watch;

#[test]
fn a_new_file_at_the_installed_path_is_noticed() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let exe = dir.path().join("ralphy.exe");
    std::fs::write(&exe, b"first").expect("writing the first binary");
    let watch = Watch::new(exe.clone());
    assert!(!watch.changed(), "the same file");
    std::fs::write(&exe, b"the second binary").expect("writing the second binary");
    assert!(watch.changed(), "a file with another length");
    std::fs::remove_file(&exe).expect("removing the binary");
    assert!(!watch.changed(), "a removed file");
}

#[test]
fn the_tray_starts_again_from_the_installed_path_with_no_window() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let installed = dir.path().join("ralphy.exe");
    let watch = Watch::new(installed.clone());
    let (program, args) = watch.restart_command();
    assert_eq!(program, installed.as_path());
    let running = std::env::current_exe().expect("the running test binary");
    assert_ne!(program, running.as_path());
    assert_eq!(args, ["tray", "--no-window"]);
    assert_eq!(watch.path(), Path::new(&installed));
}
