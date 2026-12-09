//! The port of this account's daemon, chosen once by `daemon install` and kept
//! in `daemon.toml` (ADR-0032 amendment, shared host).

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_daemon::{listen, PORT_RANGE};

/// A port answers when something accepts a TCP connection on it.
pub(super) fn port_answers(port: u16) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// Whether this account's own daemon runs on `port`: its pid file names a live
/// process, and the daemon answers there. Another account's daemon may answer
/// on the same port of a shared host.
pub(super) fn own_daemon_answers(store: &Path, port: u16) -> bool {
    super::super::describe::own_daemon_alive(store) && super::super::describe::answers(store, port)
}

/// Keep the stored port, else the port of the running daemon of this account,
/// else the first port of the range where nothing answers.
fn choose_port(
    stored: Option<u16>,
    running: Option<u16>,
    answers: impl Fn(u16) -> bool,
) -> Result<u16> {
    if let Some(port) = stored.or(running) {
        return Ok(port);
    }
    PORT_RANGE
        .clone()
        .find(|port| !answers(*port))
        .with_context(|| {
            format!(
                "no free port from {} to {} on this computer",
                PORT_RANGE.start(),
                PORT_RANGE.end()
            )
        })
}

/// Read the port of `store`, choose one when it has none, and store it.
/// `running` says whether the daemon of `store` answers on a port.
pub(super) fn settle_port(
    store: &Path,
    answers: impl Fn(u16) -> bool,
    running: impl Fn(&Path, u16) -> bool,
) -> Result<u16> {
    let toml = store.join("daemon.toml");
    let stored = listen::stored_port(&toml)?;
    let current = super::super::locate::daemon_port(store);
    let running = running(store, current).then_some(current);
    let port = choose_port(stored, running, answers)?;
    if stored != Some(port) {
        listen::store_port(&toml, port).context("storing the daemon port")?;
    }
    Ok(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_but(free: &[u16]) -> impl Fn(u16) -> bool + '_ {
        move |port| !free.contains(&port)
    }

    #[test]
    fn choose_port_keeps_the_stored_port() {
        let port = choose_port(Some(7262), None, all_but(&[7257])).unwrap();
        assert_eq!(port, 7262);
    }

    #[test]
    fn choose_port_keeps_the_running_daemons_port() {
        let port = choose_port(None, Some(7257), |_| true).unwrap();
        assert_eq!(port, 7257);
    }

    #[test]
    fn choose_port_prefers_the_stored_port_to_the_running_one() {
        let port = choose_port(Some(7262), Some(7257), |_| true).unwrap();
        assert_eq!(port, 7262);
    }

    #[test]
    fn another_accounts_daemon_is_not_this_accounts_daemon() {
        let store = tempfile::tempdir().unwrap();
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(!own_daemon_answers(store.path(), port));
    }

    #[test]
    fn choose_port_takes_the_first_free_port_of_the_range() {
        let port = choose_port(None, None, |p| p == 7257 || p == 7258).unwrap();
        assert_eq!(port, 7259);
    }

    #[test]
    fn choose_port_fails_when_the_range_is_full() {
        let err = choose_port(None, None, |_| true).unwrap_err().to_string();
        assert!(err.contains("7257") && err.contains("7266"), "{err}");
    }

    #[test]
    fn settle_port_writes_the_port_into_daemon_toml() {
        let store = tempfile::tempdir().unwrap();
        let port = settle_port(store.path(), |p| p == 7257, |_, _| false).unwrap();
        assert_eq!(port, 7258);
        let text = std::fs::read_to_string(store.path().join("daemon.toml")).unwrap();
        assert!(text.contains("port = 7258"), "{text}");
    }
}
