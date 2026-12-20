use super::*;

fn installed() -> PathBuf {
    PathBuf::from("/home/me/my apps/ralphy")
}

#[test]
fn the_desktop_file_runs_ralphy_tray() {
    let text = desktop_file(&installed(), None);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.first(), Some(&"[Desktop Entry]"));
    assert!(lines.contains(&"Type=Application"), "{text}");
    assert!(lines.contains(&"Name=Ralphy"), "{text}");
    assert!(lines.contains(&"Terminal=false"), "{text}");
    assert!(
        lines.contains(&"Exec=\"/home/me/my apps/ralphy\" tray"),
        "{text}"
    );
    assert!(
        autostart_file(&installed(), None)
            .contains("Exec=\"/home/me/my apps/ralphy\" tray --no-window\n"),
        "a login start opens no window"
    );
    assert!(
        !text.contains("Icon="),
        "no icon file, no Icon line: {text}"
    );
    let icon = Path::new("/home/me/.ralphy/ralphy.svg");
    let with_icon = desktop_file(&installed(), Some(icon));
    assert!(with_icon
        .lines()
        .any(|l| l == "Icon=/home/me/.ralphy/ralphy.svg"));
}

#[test]
fn the_app_bundle_has_no_dock_icon_and_runs_the_tray() {
    let plist = info_plist();
    assert!(
        plist.contains("<key>LSUIElement</key>\n  <true/>"),
        "{plist}"
    );
    assert!(
        plist.contains("<key>CFBundleExecutable</key>\n  <string>ralphy-tray</string>"),
        "{plist}"
    );
    assert!(
        plist.contains("<key>CFBundleIdentifier</key>\n  <string>dev.ralphy.tray</string>"),
        "{plist}"
    );
    let script = launcher_script(&installed());
    assert_eq!(
        script,
        "#!/bin/sh\nexec \"/home/me/my apps/ralphy\" tray \"$@\"\n"
    );
}

#[test]
fn the_login_agent_opens_the_bundle() {
    let home = Path::new("/Users/me");
    let bundle = home.join("Applications").join("Ralphy.app");
    let plist = tray_agent_plist(&bundle_path_in(home));
    let arguments = format!(
        "<array>\n    <string>/usr/bin/open</string>\n    <string>-g</string>\n    \
         <string>{}</string>\n    <string>--args</string>\n    \
         <string>--no-window</string>\n  </array>",
        bundle.display()
    );
    assert!(plist.contains(&arguments), "{plist}");
    assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"), "{plist}");
    assert!(
        plist.contains("<string>dev.ralphy.tray</string>"),
        "{plist}"
    );
    assert!(!plist.contains("KeepAlive"), "{plist}");
}

/// A path with every character either quoting escapes: a space, `$`, `"`, a
/// backtick, `\` and `%`.
fn awkward() -> PathBuf {
    PathBuf::from(r#"/home/a b/$x"`y\%z/ralphy"#)
}

#[test]
fn the_desktop_exec_quote_escapes_every_special_character() {
    assert_eq!(
        desktop_exec_quote(&awkward()),
        r#""/home/a b/\\$x\\"\\`y\\\\%%z/ralphy""#
    );
}

#[test]
fn the_launcher_script_escapes_every_special_character() {
    assert_eq!(
        launcher_script(&awkward()),
        "#!/bin/sh\nexec \"/home/a b/\\$x\\\"\\`y\\\\%z/ralphy\" tray \"$@\"\n"
    );
}
