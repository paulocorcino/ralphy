//! `ralphy guide` prints `llms.txt` and nothing else, from a folder that is not
//! a repo, with an empty home and no settings.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::Path;
use std::process::Command;

#[test]
fn guide_prints_llms_txt_from_an_empty_folder() {
    let home = tempfile::tempdir().expect("a temp home");
    let cwd = tempfile::tempdir().expect("a temp folder");
    let output = Command::new(env!("CARGO_BIN_EXE_ralphy"))
        .arg("guide")
        .current_dir(cwd.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("RALPHY_DAEMON_DIR", home.path())
        .env("GIT_CEILING_DIRECTORIES", cwd.path())
        .output()
        .expect("ralphy starts");
    let llms = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../llms.txt");
    let expected = std::fs::read(&llms).expect("llms.txt is at the root of the repo");

    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout == expected, "stdout is not llms.txt");
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
