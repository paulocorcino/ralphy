//! The port and the posture of this account's daemon, chosen by `daemon
//! install` and kept in `daemon.toml` (ADR-0032 amendment, shared host).

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use ralphy_daemon::{auth, listen, PORT_RANGE};

use super::super::shared_host::{self, HostFacts};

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

/// The address a shared host binds: every network of the host (S3).
const NETWORK_BIND: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

/// What `daemon install` settled beyond the port.
#[derive(Debug)]
pub(super) struct Posture {
    /// The daemon may start: no login is required, its authenticator is set,
    /// or the first-run setup is pending and arms it.
    pub(super) may_start: bool,
    /// The one line that names the port, the address and the login.
    pub(super) summary: String,
}

/// On a shared host, require the login and store the network bind, unless an
/// address is stored or a proxy with a public name reaches the daemon on
/// loopback. A host that is not shared keeps what it has.
pub(super) fn settle_posture(store: &Path, facts: &HostFacts, port: u16) -> Result<Posture> {
    let toml = store.join("daemon.toml");
    let stored = listen::stored_bind(&toml)?;
    let shared = shared_host::is_shared(facts);
    let bind = match stored {
        Some(bind) => bind,
        None if shared && !auth::has_public_name_in(store) => {
            listen::store_bind(&toml, NETWORK_BIND).context("storing the daemon address")?;
            NETWORK_BIND
        }
        None => IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    if shared {
        auth::set_require_login_in(store, true).context("turning on the required login")?;
    }
    let login = if auth::require_login_enabled_in(store) {
        ", login required"
    } else {
        ""
    };
    Ok(Posture {
        may_start: shared_host::login_ready(store)?,
        summary: format!("port {port}, address {bind}{login}"),
    })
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

    const SHARED: HostFacts = HostFacts {
        neighbor_answers: false,
        person_accounts: 2,
    };
    const SINGLE: HostFacts = HostFacts {
        neighbor_answers: false,
        person_accounts: 1,
    };

    #[test]
    fn a_shared_install_binds_the_network_and_requires_a_login() {
        let store = tempfile::tempdir().unwrap();
        ralphy_daemon::setup::first_start(store.path(), "host").unwrap();
        ralphy_daemon::setup::finish(store.path()).unwrap();
        let posture = settle_posture(store.path(), &SHARED, 7258).unwrap();
        let text = std::fs::read_to_string(store.path().join("daemon.toml")).unwrap();
        assert!(text.contains("bind = \"0.0.0.0\""), "{text}");
        assert!(store.path().join("daemon-require-login").exists());
        assert!(!posture.may_start, "no authenticator is set up yet");
    }

    #[test]
    fn a_single_user_install_keeps_loopback_and_the_open_login() {
        let store = tempfile::tempdir().unwrap();
        let posture = settle_posture(store.path(), &SINGLE, 7258).unwrap();
        let toml = store.path().join("daemon.toml");
        assert_eq!(listen::stored_bind(&toml).unwrap(), None);
        assert!(!store.path().join("daemon-require-login").exists());
        assert!(posture.may_start);
        assert_eq!(posture.summary, "port 7258, address 127.0.0.1");
    }

    #[test]
    fn a_public_name_keeps_loopback_on_a_shared_host() {
        let store = tempfile::tempdir().unwrap();
        let toml = store.path().join("daemon.toml");
        listen::store_public_names(&toml, &["ralphy.example.com".to_owned()]).unwrap();
        for facts in [&SHARED, &SINGLE] {
            let posture = settle_posture(store.path(), facts, 7257).unwrap();
            assert_eq!(
                posture.summary,
                "port 7257, address 127.0.0.1, login required"
            );
        }
        assert_eq!(listen::stored_bind(&toml).unwrap(), None);
    }

    #[test]
    fn install_does_not_start_a_daemon_that_would_refuse_to_start() {
        let store = tempfile::tempdir().unwrap();
        ralphy_daemon::setup::first_start(store.path(), "host").unwrap();
        ralphy_daemon::setup::finish(store.path()).unwrap();
        auth::set_require_login_in(store.path(), true).unwrap();
        let posture = settle_posture(store.path(), &SINGLE, 7257).unwrap();
        assert!(!posture.may_start);
    }

    #[test]
    fn install_reports_port_address_and_login_in_one_line() {
        let store = tempfile::tempdir().unwrap();
        let posture = settle_posture(store.path(), &SHARED, 7258).unwrap();
        assert_eq!(
            posture.summary,
            "port 7258, address 0.0.0.0, login required"
        );
    }
}
