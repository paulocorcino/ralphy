//! The link step of `daemon install`: while the first-run setup is pending,
//! print its link on a terminal and open it in the browser through the
//! owner-only page, so no command line holds the setup code (ADR-0102 D4).

use std::io::Write;
use std::net::IpAddr;
use std::path::Path;

use anyhow::{bail, Context, Result};
use ralphy_daemon::setup;

use super::super::setup_link;

/// What the process knows about where it runs.
pub(super) struct Facts {
    pub(super) terminal: bool,
    pub(super) ssh: bool,
    pub(super) desktop: bool,
}

impl Facts {
    pub(super) fn from_process() -> Self {
        use std::io::IsTerminal;
        let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        Self {
            terminal: std::io::stdout().is_terminal(),
            ssh: set("SSH_CONNECTION") || set("SSH_CLIENT"),
            desktop: cfg!(any(windows, target_os = "macos"))
                || set("DISPLAY")
                || set("WAYLAND_DISPLAY"),
        }
    }
}

/// A browser opens only for a person at a terminal on a desktop: `host add`
/// runs `daemon install` over ssh with a pipe, and opens nothing.
pub(super) fn may_open(facts: &Facts) -> bool {
    facts.terminal && !facts.ssh && facts.desktop
}

/// Print the link of a pending setup, and open its page when the facts allow.
/// A page that cannot be written or opened is one line, not an error.
pub(super) fn show(
    store: &Path,
    (bind, port): (IpAddr, u16),
    facts: &Facts,
    open: impl FnOnce(&Path) -> Result<()>,
    out: &mut dyn Write,
) -> Result<()> {
    if setup::read_state(store)?.is_done() {
        return Ok(());
    }
    let Some(code) = setup::read_code(store)? else {
        return Ok(());
    };
    let link = setup_link::link(bind, port, &code);
    if facts.terminal {
        writeln!(out, "to finish the setup, open {link}")?;
    } else {
        writeln!(
            out,
            "the first-run setup is pending: `ralphy daemon status` shows its link"
        )?;
    }
    if may_open(facts) {
        let opened = setup::write_link_page(store, &link).and_then(|page| open(&page));
        match opened {
            Ok(()) => writeln!(out, "opened the setup in your browser")?,
            Err(e) => writeln!(out, "could not open the browser: {e:#}")?,
        }
    }
    Ok(())
}

/// The program that opens a file with the default application of this system.
#[cfg(windows)]
const OPENER: &str = "explorer.exe";
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(all(unix, not(target_os = "macos")))]
const OPENER: &str = "xdg-open";

/// Open `page` with the system opener, spawned directly with the path as its
/// one argument.
pub(super) fn open_page(page: &Path) -> Result<()> {
    let status = std::process::Command::new(OPENER)
        .arg(page)
        .status()
        .with_context(|| format!("running {OPENER}"))?;
    // explorer.exe exits with 1 after it opened the file.
    if !status.success() && !cfg!(windows) {
        bail!("{OPENER} failed ({status})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::super::{install_port::Posture, install_with, AfterRegistration};
    use super::*;

    const BIND: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn pending_store() -> (tempfile::TempDir, String) {
        let store = tempfile::tempdir().unwrap();
        let first = setup::first_start(store.path(), "testhost").unwrap();
        let setup::FirstStart::Pending(code) = first else {
            panic!("a new store has a pending setup");
        };
        let code = code.expose().to_owned();
        (store, code)
    }

    fn desktop() -> Facts {
        Facts {
            terminal: true,
            ssh: false,
            desktop: true,
        }
    }

    /// `install_with` on a registered install, with the link step over `facts`;
    /// returns what it printed and the arguments the opener got.
    fn install(store: &Path, facts: &Facts, fail: bool) -> (Result<()>, String, Vec<PathBuf>) {
        let opened = RefCell::new(Vec::new());
        let open = |page: &Path| {
            opened.borrow_mut().push(page.to_path_buf());
            if fail {
                bail!("no browser program");
            }
            Ok(())
        };
        let posture = Posture {
            may_start: true,
            summary: "port 7257, address 127.0.0.1".to_owned(),
        };
        let mut out = Vec::new();
        let result = install_with(
            &posture,
            || Ok(AfterRegistration::AlreadyRegistered),
            || Ok(()),
            |out| show(store, (BIND, 7257), facts, open, out),
            &mut out,
        );
        let printed = String::from_utf8(out).unwrap();
        (result, printed, opened.into_inner())
    }

    #[test]
    fn install_on_a_pending_setup_prints_the_link_and_opens_the_page() {
        let (store, _code) = pending_store();
        let (result, out, opened) = install(store.path(), &desktop(), false);
        result.unwrap();
        assert!(out.contains("#setup="), "{out}");
        assert_eq!(opened, [store.path().join("setup-link.html")]);
    }

    #[test]
    fn the_opener_never_gets_the_setup_code() {
        let (store, code) = pending_store();
        let (_, _, opened) = install(store.path(), &desktop(), false);
        let [page] = opened.as_slice() else {
            panic!("the opener runs once: {opened:?}");
        };
        let arg = page.to_string_lossy();
        assert!(!arg.contains(&code), "{arg}");
        assert!(!arg.contains("#setup"), "{arg}");
    }

    #[test]
    fn install_over_ssh_opens_no_browser() {
        let (store, _code) = pending_store();
        let over_ssh = Facts {
            ssh: true,
            ..desktop()
        };
        let (result, _out, opened) = install(store.path(), &over_ssh, false);
        result.unwrap();
        assert!(opened.is_empty(), "{opened:?}");
    }

    #[test]
    fn install_without_a_terminal_prints_no_link_and_opens_no_browser() {
        let (store, _code) = pending_store();
        let piped = Facts {
            terminal: false,
            ..desktop()
        };
        let (result, out, opened) = install(store.path(), &piped, false);
        result.unwrap();
        assert!(opened.is_empty(), "{opened:?}");
        assert!(!out.contains("#setup="), "{out}");
        assert!(out.contains("ralphy daemon status"), "{out}");
    }

    #[test]
    fn install_without_a_desktop_opens_no_browser() {
        let (store, _code) = pending_store();
        let headless = Facts {
            desktop: false,
            ..desktop()
        };
        let (result, out, opened) = install(store.path(), &headless, false);
        result.unwrap();
        assert!(opened.is_empty(), "{opened:?}");
        assert!(out.contains("#setup="), "{out}");
    }

    #[test]
    fn a_link_step_that_fails_does_not_fail_the_install() {
        let store = tempfile::tempdir().unwrap();
        std::fs::write(store.path().join("setup.toml"), "status = \"maybe\"\n").unwrap();
        let (result, out, opened) = install(store.path(), &desktop(), false);
        result.unwrap();
        assert!(opened.is_empty(), "{opened:?}");
        let lines: Vec<_> = out.lines().filter(|l| l.contains("setup link")).collect();
        assert_eq!(lines.len(), 1, "{out}");
    }

    #[test]
    fn a_failed_opener_is_not_an_error() {
        let (store, code) = pending_store();
        let (result, out, _) = install(store.path(), &desktop(), true);
        result.unwrap();
        let lines: Vec<_> = out
            .lines()
            .filter(|l| l.contains("could not open"))
            .collect();
        assert_eq!(lines.len(), 1, "{out}");
        assert!(!lines[0].contains(&code), "{}", lines[0]);
    }
}
