//! The text of the tray's Linux and macOS entries: the desktop file, the app
//! bundle and its login agent (ADR-0097 D5, D10). Host-independent, so every
//! host tests every format.

use std::path::{Path, PathBuf};

use super::xml_escape;

/// The tray's desktop file in the applications menu.
pub(crate) const DESKTOP_FILE_NAME: &str = "ralphy.desktop";
/// The tray's XDG autostart entry.
pub(crate) const AUTOSTART_FILE_NAME: &str = "ralphy-tray.desktop";
/// The macOS app bundle of the tray, in `~/Applications`.
pub(crate) const BUNDLE_NAME: &str = "Ralphy.app";
/// The executable inside the bundle, and its `CFBundleExecutable`.
pub(crate) const BUNDLE_EXECUTABLE: &str = "ralphy-tray";
/// The bundle identifier, and the label of the tray's launchd agent.
pub(crate) const TRAY_AGENT_LABEL: &str = "dev.ralphy.tray";

/// The option of `ralphy tray` that opens no ADE window: a login start has it
/// (ADR-0097 D22).
pub(crate) const NO_WINDOW: &str = "--no-window";

/// Where the app bundle goes under `home`.
pub(crate) fn bundle_path_in(home: &Path) -> PathBuf {
    home.join("Applications").join(BUNDLE_NAME)
}

/// The desktop file that runs `ralphy tray`; `Icon=` only when an icon file exists.
pub(crate) fn desktop_file(program: &Path, icon: Option<&Path>) -> String {
    desktop_entry(program, "tray", icon)
}

/// The XDG autostart entry: the same desktop file, with no window at login.
pub(crate) fn autostart_file(program: &Path, icon: Option<&Path>) -> String {
    desktop_entry(program, &format!("tray {NO_WINDOW}"), icon)
}

fn desktop_entry(program: &Path, command: &str, icon: Option<&Path>) -> String {
    let icon = icon.map_or_default(|path| format!("Icon={}\n", path.display()));
    format!(
        "[Desktop Entry]\nType=Application\nName=Ralphy\n\
         Comment=Opens the Ralphy tray\nExec={} {command}\n{icon}Terminal=false\n",
        desktop_exec_quote(program)
    )
}

/// `program` as one quoted `Exec` argument: the Desktop Entry spec escapes
/// `"`, `` ` ``, `$` and `\` inside quotes, then the string value doubles `\`
/// again; `%` is a field code and doubles.
fn desktop_exec_quote(program: &Path) -> String {
    let mut out = String::from("\"");
    for c in program.display().to_string().chars() {
        match c {
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `Contents/Info.plist` of the bundle: `LSUIElement` keeps it out of the Dock.
pub(crate) fn info_plist() -> String {
    plist(&format!(
        "\x20 <key>CFBundleName</key>\n\
         \x20 <string>Ralphy</string>\n\
         \x20 <key>CFBundleExecutable</key>\n\
         \x20 <string>{BUNDLE_EXECUTABLE}</string>\n\
         \x20 <key>CFBundleIdentifier</key>\n\
         \x20 <string>{TRAY_AGENT_LABEL}</string>\n\
         \x20 <key>CFBundlePackageType</key>\n\
         \x20 <string>APPL</string>\n\
         \x20 <key>LSUIElement</key>\n\
         \x20 <true/>\n"
    ))
}

/// `Contents/MacOS/ralphy-tray`: a shell script that runs `ralphy tray`
/// with the arguments `open --args` gives it.
pub(crate) fn launcher_script(program: &Path) -> String {
    let mut quoted = String::new();
    for c in program.display().to_string().chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    format!("#!/bin/sh\nexec \"{quoted}\" tray \"$@\"\n")
}

/// The login agent that opens `bundle` at login, with no ADE window. No
/// `KeepAlive`: a tray the user quit stays closed (ADR-0097 D5).
pub(crate) fn tray_agent_plist(bundle: &Path) -> String {
    let bundle = xml_escape(&bundle.display().to_string());
    plist(&format!(
        "\x20 <key>Label</key>\n\
         \x20 <string>{TRAY_AGENT_LABEL}</string>\n\
         \x20 <key>ProgramArguments</key>\n\
         \x20 <array>\n\
         \x20   <string>/usr/bin/open</string>\n\
         \x20   <string>-g</string>\n\
         \x20   <string>{bundle}</string>\n\
         \x20   <string>--args</string>\n\
         \x20   <string>{NO_WINDOW}</string>\n\
         \x20 </array>\n\
         \x20 <key>RunAtLoad</key>\n\
         \x20 <true/>\n"
    ))
}

/// A plist document whose top dictionary holds `body`.
fn plist(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{body}</dict>\n</plist>\n"
    )
}

#[cfg(test)]
mod tests;
