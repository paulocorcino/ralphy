//! The command line of the browser the tray starts: a fake browser child
//! records its arguments, so no real browser opens.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::path::Path;

#[test]
fn no_browser_command_line_holds_the_setup_code() {
    let store = tempfile::tempdir().expect("a temp store");
    let page = store.path().join("setup-link.html");
    std::fs::write(&page, "<!doctype html>").expect("a stand-in page");
    let target = ralphy_tray::Target::Page(page.clone());
    let browser = Path::new(env!("CARGO_BIN_EXE_browser_test_child"));
    let mut child =
        ralphy_tray::launch_app_window(browser, &target, store.path()).expect("start the child");
    let status = child.wait().expect("the fake browser ends");
    assert!(status.success(), "{status}");
    let recorded = store.path().join("app-window").join("args.txt");
    let args = std::fs::read_to_string(&recorded).expect("the recorded arguments");
    let want = format!("--app={}", ralphy_tray::file_url(&page));
    assert!(args.lines().any(|arg| arg == want), "{args}");
    assert!(!args.contains("setup="), "{args}");
}
