//! The ADE window: an Edge, Chrome or Chromium app window with its own
//! profile, or the default browser when none is installed (ADR-0097 D7).

#[cfg(windows)]
mod focus_windows;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use anyhow::{bail, Context, Result};

/// The browser profile folder of the app window, under the store.
const PROFILE: &str = "app-window";

/// The arguments that open `url` as an app window with a profile of its own,
/// no sync and no extensions.
pub(crate) fn app_window_args(url: &str, store: &Path) -> Vec<OsString> {
    let mut profile = OsString::from("--user-data-dir=");
    profile.push(store.join(PROFILE));
    vec![
        format!("--app={url}").into(),
        profile,
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-sync".into(),
        "--disable-extensions".into(),
    ]
}

/// What the ADE window opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A web address: the ADE.
    Address(String),
    /// An owner-only page on disk that moves the browser to a link that must
    /// not be on a command line (ADR-0102 D4).
    Page(PathBuf),
}

impl Target {
    /// The URL the browser gets.
    pub(crate) fn url(&self) -> String {
        match self {
            Target::Address(address) => address.clone(),
            Target::Page(page) => file_url(page),
        }
    }
}

/// The `file://` URL of `path`, each segment percent-encoded.
pub fn file_url(path: &Path) -> String {
    file_url_from(&path.to_string_lossy(), std::path::MAIN_SEPARATOR)
}

/// The `file://` URL of the path `text`, whose folders are split by `separator`.
pub(crate) fn file_url_from(text: &str, separator: char) -> String {
    let mut url = String::from("file://");
    let text = if let Some(share) = unc_share(text, separator) {
        share
    } else {
        let text = text.strip_prefix(r"\\?\").unwrap_or(text);
        if !text.starts_with(separator) {
            url.push('/');
        }
        text
    };
    push_encoded(&mut url, text, separator);
    url
}

/// The `server\share\…` part of a Windows network path, plain or `\\?\UNC\`.
fn unc_share(text: &str, separator: char) -> Option<&str> {
    if separator != '\\' {
        return None;
    }
    text.strip_prefix(r"\\?\UNC\").or_else(|| {
        text.strip_prefix(r"\\")
            .filter(|rest| !rest.starts_with(r"?\"))
    })
}

fn push_encoded(url: &mut String, text: &str, separator: char) {
    for ch in text.chars() {
        match ch {
            c if c == separator => url.push('/'),
            c if c.is_ascii_alphanumeric() || "-._~:/".contains(c) => url.push(c),
            c => {
                let mut bytes = [0u8; 4];
                for byte in c.encode_utf8(&mut bytes).bytes() {
                    url.push('%');
                    url.push(hex_digit(byte >> 4));
                    url.push(hex_digit(byte & 0xF));
                }
            }
        }
    }
}

fn hex_digit(nibble: u8) -> char {
    char::from_digit(u32::from(nibble), 16).map_or('0', |d| d.to_ascii_uppercase())
}

/// Start `browser` as an app window on `target`, with its profile under `store`.
pub fn launch_app_window(browser: &Path, target: &Target, store: &Path) -> Result<Child> {
    Command::new(browser)
        .args(app_window_args(&target.url(), store))
        .spawn()
        .with_context(|| format!("starting {}", browser.display()))
}

/// Open `target` in an app window, or in the default browser when no app
/// browser is installed: the app window's process, when there is one.
fn launch(target: &Target, store: &Path) -> Result<Option<Child>> {
    match choose(&system_candidates(), Path::is_file) {
        Launch::App(exe) => launch_app_window(&exe, target, store).map(Some),
        Launch::Default => open_default(&target.url()).map(|()| None),
    }
}

/// Open `target` once and keep no handle: the browser of a command that ends.
pub fn open_once(target: &Target, store: &Path) -> Result<()> {
    launch(target, store).map(drop)
}

/// The Windows browser paths to try, in order, under each base folder that
/// `var` names: Edge, then Chrome, then Chromium.
pub(crate) fn windows_candidates(var: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    const PROGRAMS: [&[&str]; 3] = [
        &["Microsoft", "Edge", "Application", "msedge.exe"],
        &["Google", "Chrome", "Application", "chrome.exe"],
        &["Chromium", "Application", "chrome.exe"],
    ];
    ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(var)
        .flat_map(|base| {
            PROGRAMS.map(|parts| parts.iter().fold(PathBuf::from(&base), |p, s| p.join(s)))
        })
        .collect()
}

/// The Linux browser paths to try, in order, in each folder of `path`.
pub(crate) fn linux_candidates(path: &OsStr) -> Vec<PathBuf> {
    const NAMES: [&str; 4] = [
        "microsoft-edge",
        "google-chrome",
        "chromium",
        "chromium-browser",
    ];
    std::env::split_paths(path)
        .flat_map(|dir| NAMES.map(|name| dir.join(name)))
        .collect()
}

/// The macOS browser paths to try, in order.
pub(crate) fn macos_candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
    ]
}

/// How the ADE window opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Launch {
    /// An app window of this browser program.
    App(PathBuf),
    /// The default browser, in a normal tab.
    Default,
}

/// The first candidate that `exists`, or the default browser.
pub(crate) fn choose(candidates: &[PathBuf], exists: impl Fn(&Path) -> bool) -> Launch {
    candidates
        .iter()
        .find(|path| exists(path))
        .map_or(Launch::Default, |path| Launch::App(path.clone()))
}

/// Whether a window title is the ADE's: `Ralphy`, after an optional
/// `(<digits>) ` that counts the attention requests.
#[cfg(any(windows, test))]
pub(crate) fn is_ade_title(title: &str) -> bool {
    without_count(title).starts_with("Ralphy")
}

#[cfg(any(windows, test))]
fn without_count(title: &str) -> &str {
    let Some((count, rest)) = title.strip_prefix('(').and_then(|t| t.split_once(") ")) else {
        return title;
    };
    if !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()) {
        rest
    } else {
        title
    }
}

fn system_candidates() -> Vec<PathBuf> {
    if cfg!(windows) {
        windows_candidates(&|name| std::env::var_os(name))
    } else if cfg!(target_os = "macos") {
        macos_candidates()
    } else {
        linux_candidates(&std::env::var_os("PATH").unwrap_or_default())
    }
}

/// The ADE window this tray opened, and the browser process behind it.
#[derive(Debug)]
pub(crate) struct Browser {
    store: PathBuf,
    child: Option<Child>,
}

impl Browser {
    /// A browser whose app window keeps its profile under `store`.
    pub(crate) fn new(store: PathBuf) -> Self {
        Self { store, child: None }
    }

    /// Bring the open ADE window to the front, or open `target` in a new one.
    pub(crate) fn open(&mut self, target: &Target) -> Result<()> {
        if self.focus_open_window() {
            return Ok(());
        }
        if let Some(child) = launch(target, &self.store)? {
            self.adopt(child);
        }
        Ok(())
    }

    /// End the browser process this `Browser` started, and nothing else.
    pub(crate) fn close(&mut self) -> Result<()> {
        let Some(mut child) = self.child.take() else {
            return Ok(());
        };
        child.kill().context("closing the ADE window")?;
        child
            .wait()
            .context("waiting for the ADE window to close")?;
        Ok(())
    }

    /// Keep the handle of a live browser process: the browser hands a new
    /// window to it and the launcher exits, so the new handle is a dead one.
    fn adopt(&mut self, launched: Child) {
        let stored_runs = self
            .child
            .as_mut()
            .is_some_and(|stored| matches!(stored.try_wait(), Ok(None)));
        if !stored_runs {
            self.child = Some(launched);
            return;
        }
        std::thread::spawn(move || {
            let mut launched = launched;
            if let Err(e) = launched.wait() {
                tracing::warn!("cannot wait for the browser launcher: {e}");
            }
        });
    }

    fn focus_open_window(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(None) => focus(child.id()),
            Ok(Some(_)) => {
                self.child = None;
                false
            }
            Err(e) => {
                tracing::warn!("cannot tell if the ADE window is open: {e}");
                false
            }
        }
    }
}

#[cfg(windows)]
fn focus(pid: u32) -> bool {
    focus_windows::focus_ade_window(pid)
}

#[cfg(not(windows))]
fn focus(_pid: u32) -> bool {
    false
}

/// The default browser gets only a web address or an HTML page: on Windows
/// the shell would run a program path too.
fn ensure_web_address(url: &str) -> Result<()> {
    if url.starts_with("http://") || url.starts_with("https://") || is_html_page(url) {
        return Ok(());
    }
    bail!("the ADE address is not a web address: {url}")
}

/// A `file:///` URL with no query and no fragment whose path ends in `.html`.
fn is_html_page(url: &str) -> bool {
    let Some(path) = url.strip_prefix("file:///") else {
        return false;
    };
    let plain = !path.contains(['?', '#']);
    let html = path
        .rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("html"));
    plain && html
}

#[cfg(windows)]
#[expect(unsafe_code, reason = "FFI: ShellExecuteW")]
fn open_default(url: &str) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    ensure_web_address(url)?;
    let wide = |text: &str| -> Vec<u16> { OsStr::new(text).encode_wide().chain([0]).collect() };
    let (verb, file) = (wide("open"), wide(url));
    let none = std::ptr::null();
    // SAFETY: NUL-terminated strings that outlive the call; no window, parameters or folder.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            none,
            none,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW reports success with a value above 32.
    if code.addr() <= 32 {
        bail!("the default browser did not open (code {})", code.addr());
    }
    Ok(())
}

#[cfg(not(windows))]
fn open_default(url: &str) -> Result<()> {
    ensure_web_address(url)?;
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(opener)
        .arg(url)
        .spawn()
        .with_context(|| format!("starting {opener}"))?;
    std::thread::spawn(move || match child.wait() {
        Ok(status) if status.success() => {}
        Ok(status) => tracing::warn!("{opener} ended with {status}"),
        Err(e) => tracing::warn!("waiting for {opener}: {e}"),
    });
    Ok(())
}

#[cfg(test)]
mod tests;
