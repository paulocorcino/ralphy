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
    for title in ["New Tab", "My Ralphy notes", "(x) Ralphy"] {
        assert!(!is_ade_title(title), "{title}");
    }
}
