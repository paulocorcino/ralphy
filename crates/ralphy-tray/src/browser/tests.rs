use super::*;

fn under(base: &str, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from(base), |path, part| path.join(part))
}

#[test]
fn the_app_window_gets_its_own_profile_and_no_sync_or_extensions() {
    let store = Path::new("store");
    let mut profile = OsString::from("--user-data-dir=");
    profile.push(store.join("app-window"));
    let want: Vec<OsString> = vec![
        "--app=http://127.0.0.1:7300/".into(),
        profile,
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-sync".into(),
        "--disable-extensions".into(),
    ];
    assert_eq!(app_window_args("http://127.0.0.1:7300/", store), want);
}

#[test]
fn windows_looks_for_edge_then_chrome_then_chromium() {
    let var = |name: &str| match name {
        "ProgramFiles(x86)" => Some(OsString::from("x86")),
        "ProgramFiles" => Some(OsString::from("pf")),
        "LOCALAPPDATA" => Some(OsString::from("local")),
        _ => None,
    };
    let edge = ["Microsoft", "Edge", "Application", "msedge.exe"];
    let chrome = ["Google", "Chrome", "Application", "chrome.exe"];
    let chromium = ["Chromium", "Application", "chrome.exe"];
    let mut want = Vec::new();
    for base in ["x86", "pf", "local"] {
        want.extend([
            under(base, &edge),
            under(base, &chrome),
            under(base, &chromium),
        ]);
    }
    assert_eq!(windows_candidates(&var), want);
}

#[test]
fn linux_and_macos_look_for_the_same_browsers_in_order() {
    let path = std::env::join_paths(["first", "second"]).expect("plain folder names join");
    let names = [
        "microsoft-edge",
        "google-chrome",
        "chromium",
        "chromium-browser",
    ];
    let want: Vec<PathBuf> = ["first", "second"]
        .iter()
        .flat_map(|dir| names.iter().map(move |name| Path::new(dir).join(name)))
        .collect();
    assert_eq!(linux_candidates(&path), want);
    assert_eq!(
        macos_candidates(),
        vec![
            PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        ]
    );
}

#[test]
fn with_no_browser_the_default_browser_opens() {
    let candidates = [PathBuf::from("edge"), PathBuf::from("chrome")];
    assert_eq!(choose(&candidates, |_| false), Launch::Default);
}

#[test]
fn the_ade_window_is_found_by_its_title() {
    for title in ["Ralphy", "(3) Ralphy", "Ralphy · detached file"] {
        assert!(is_ade_title(title), "{title}");
    }
    for title in ["New Tab", "My Ralphy notes", "(x) Ralphy", "() Ralphy"] {
        assert!(!is_ade_title(title), "{title}");
    }
}

/// A child that runs for a while: this test binary, running the parked test.
fn spawn_this_binary(args: &[&str]) -> Child {
    let exe = std::env::current_exe().expect("the test binary path");
    Command::new(exe)
        .args(args)
        .spawn()
        .expect("spawn the test binary")
}

const PARK_VAR: &str = "RALPHY_TRAY_TEST_PARK";

/// A test run alone returns at once; the launch tests start this binary with
/// `PARK_VAR` set to get a child that stays alive.
#[test]
fn parked_child_of_the_launch_tests() {
    if std::env::var_os(PARK_VAR).is_some() {
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}

/// Closes the browser, and so its parked child, when the test ends, even on a
/// failed assert.
struct ClosesOnDrop(Browser);

impl Drop for ClosesOnDrop {
    fn drop(&mut self) {
        let closed = self.0.close();
        assert!(
            closed.is_ok() || std::thread::panicking(),
            "closing the browser: {closed:?}"
        );
    }
}

#[test]
fn a_launcher_that_hands_off_does_not_replace_the_live_browser() {
    let exe = std::env::current_exe().expect("the test binary path");
    let live = Command::new(exe)
        .args([
            "--exact",
            "browser::tests::parked_child_of_the_launch_tests",
        ])
        .env(PARK_VAR, "1")
        .spawn()
        .expect("spawn the parked child");
    let live_pid = live.id();
    let mut guard = ClosesOnDrop(Browser::new(PathBuf::from("store")));
    let browser = &mut guard.0;
    browser.child = Some(live);
    browser.adopt(spawn_this_binary(&["--list"]));
    let kept = browser.child.as_ref().map(Child::id);
    browser.close().expect("closing the live browser");
    assert_eq!(kept, Some(live_pid));
}

#[test]
fn a_launch_with_no_live_browser_is_stored() {
    let mut browser = Browser::new(PathBuf::from("store"));
    let launched = spawn_this_binary(&["--list"]);
    let pid = launched.id();
    browser.adopt(launched);
    assert_eq!(browser.child.as_ref().map(Child::id), Some(pid));
}

#[test]
fn a_page_path_becomes_a_file_url() {
    assert_eq!(
        file_url_from(r"C:\Users\a b\.ralphy\setup-link.html", '\\'),
        "file:///C:/Users/a%20b/.ralphy/setup-link.html"
    );
    assert_eq!(
        file_url_from(r"\\?\C:\Users\a\x.html", '\\'),
        "file:///C:/Users/a/x.html"
    );
    assert_eq!(
        file_url_from("/home/a/.ralphy/x.html", '/'),
        "file:///home/a/.ralphy/x.html"
    );
    let native = std::env::temp_dir().join("a b").join("x.html");
    assert!(file_url(&native).starts_with("file:///"), "{native:?}");
    assert!(file_url(&native).ends_with("/a%20b/x.html"), "{native:?}");
}

#[test]
fn a_page_path_with_special_characters_is_encoded() {
    assert_eq!(
        file_url_from(r"C:\Usuários\a#b\50%\x.html", '\\'),
        "file:///C:/Usu%C3%A1rios/a%23b/50%25/x.html"
    );
}

#[test]
fn a_network_path_becomes_a_file_url_with_its_server() {
    for path in [r"\\?\UNC\server\share\x.html", r"\\server\share\x.html"] {
        assert_eq!(
            file_url_from(path, '\\'),
            "file://server/share/x.html",
            "{path}"
        );
    }
}

#[test]
fn the_default_browser_gets_only_a_web_address_or_a_plain_html_page() {
    for url in [
        "http://127.0.0.1:7300/",
        "https://example.com/",
        "file:///C:/a/setup-link.html",
    ] {
        assert!(ensure_web_address(url).is_ok(), "{url}");
    }
    for url in [
        "file:///C:/a.exe",
        "file:///C:/a.exe#.html",
        "file:///C:/a.exe?.html",
        "C:/a.html",
        "x.html",
    ] {
        assert!(ensure_web_address(url).is_err(), "{url}");
    }
}
