//! The first-run setup as the CLI shows it (ADR-0102): the first start of the
//! foreground daemon, and the setup line of `ralphy daemon status`. The setup
//! code is a secret (ADR-0072 D7): it is printed only on a terminal, never to
//! a log, because stdout is `daemon.log` under autostart and after a restart.

use std::io::IsTerminal;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

use anyhow::{Context, Result};
use ralphy_daemon::identity;
use ralphy_daemon::setup::{self, FirstStart, SetupCode};

/// Run the first start on `store`; while the setup is pending, print its link
/// when stdout is a terminal, else log where to find it.
pub(super) fn start(store: &Path, bind: IpAddr, port: u16) -> Result<()> {
    let host = hostname::get().map_or_default(|h| h.to_string_lossy().into_owned());
    let named = identity::load_from(&store.join("daemon.toml"))?.is_some();
    let first = setup::first_start(store, &host).context("starting the first-run setup")?;
    if !named {
        if let Some(id) = identity::load_from(&store.join("daemon.toml"))? {
            tracing::info!(name = %id.name, "the first start named this daemon");
        }
    }
    let FirstStart::Pending(code) = first else {
        return Ok(());
    };
    // Port 0 is known only once the daemon listens: no link to give yet.
    if std::io::stdout().is_terminal() && port != 0 {
        outln!("to finish the setup, open {}", link(bind, port, &code));
    } else {
        tracing::info!("the first-run setup is pending: `ralphy daemon status` shows its link");
    }
    Ok(())
}

/// The setup line of `ralphy daemon status` for `store`.
pub(super) fn status_line(store: &Path, bind: IpAddr, port: u16) -> Result<String> {
    if setup::read_state(store)?.is_done() {
        return Ok("setup: done".to_owned());
    }
    Ok(match setup::read_code(store)? {
        Some(code) => format!("setup: pending — open {}", link(bind, port, &code)),
        None => "setup: pending — start the daemon to get the setup link".to_owned(),
    })
}

pub(super) fn link(bind: IpAddr, port: u16, code: &SetupCode) -> String {
    setup::setup_link(&link_host(bind), port, code)
}

/// The host a browser on this computer opens for `bind`: loopback for an
/// address that means "every address", else the address itself.
fn link_host(bind: IpAddr) -> String {
    match bind {
        IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.to_string(),
        IpAddr::V6(ip) if ip.is_unspecified() => format!("[{}]", Ipv6Addr::LOCALHOST),
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => format!("[{ip}]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(bind: &str) -> String {
        link_host(bind.parse().expect("an IP address"))
    }

    #[test]
    fn the_link_uses_loopback_for_an_unspecified_bind() {
        assert_eq!(host("127.0.0.1"), "127.0.0.1");
        assert_eq!(host("0.0.0.0"), "127.0.0.1");
        assert_eq!(host("192.168.1.5"), "192.168.1.5");
        assert_eq!(host("::"), "[::1]");
        assert_eq!(host("fe80::1"), "[fe80::1]");
    }
}
