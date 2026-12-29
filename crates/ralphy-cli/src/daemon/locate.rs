//! Which port and address the daemon of this account uses.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Result};
use ralphy_daemon::{listen, pidfile};

/// The port of the daemon of `store`: the `--port` it was started with, else the
/// port stored in its `daemon.toml`, else the default.
pub(crate) fn daemon_port(store: &Path) -> u16 {
    if let Some(port) = recorded_port(&pidfile::read_args_in(store)) {
        return port;
    }
    let toml = store.join("daemon.toml");
    match listen::stored_port(&toml) {
        Ok(stored) => stored.unwrap_or(ralphy_daemon::DEFAULT_PORT),
        Err(e) => {
            tracing::warn!(error = %e, "could not read the stored port");
            ralphy_daemon::DEFAULT_PORT
        }
    }
}

/// Where this computer reaches the daemon of `store`: a daemon on one address of the network does
/// not answer on 127.0.0.1.
pub(crate) fn daemon_address(store: &Path, port: u16) -> SocketAddr {
    let bind = listen::recorded_bind(store).unwrap_or_else(|e| {
        tracing::warn!(error = %format!("{e:#}"), "could not read the stored address");
        Ipv4Addr::LOCALHOST.into()
    });
    let reached = match bind {
        IpAddr::V4(ip) if ip.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
        IpAddr::V6(ip) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        IpAddr::V4(_) | IpAddr::V6(_) => bind,
    };
    SocketAddr::new(reached, port)
}

/// The port `ralphy daemon` listens on: the `--port` flag, else the port stored
/// in `toml`, else the default. A stored port that `bind` cannot take stops the
/// start: the daemon never moves to another port on its own.
pub(crate) fn listen_port(flag: Option<u16>, toml: &Path, bind: IpAddr) -> Result<u16> {
    if let Some(port) = flag {
        return Ok(port);
    }
    let Some(port) = listen::stored_port(toml)? else {
        return Ok(ralphy_daemon::DEFAULT_PORT);
    };
    match TcpListener::bind(SocketAddr::new(bind, port)) {
        Ok(_probe) => Ok(port),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            bail!(taken_port_error(port, toml, &holder_of(port)))
        }
        Err(_) => Ok(port),
    }
}

/// The address `ralphy daemon` listens on: the `--bind` flag, else the address
/// stored in `toml`, else 127.0.0.1.
pub(crate) fn listen_bind(flag: Option<IpAddr>, toml: &Path) -> Result<IpAddr> {
    if let Some(bind) = flag {
        return Ok(bind);
    }
    Ok(listen::stored_bind(toml)?.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)))
}

/// The names `ralphy daemon` accepts: the `--allowed-host` flags, else the
/// public names stored in `toml`.
pub(crate) fn allowed_hosts(flags: &[String], toml: &Path) -> Result<Vec<String>> {
    if flags.is_empty() {
        listen::stored_public_names(toml)
    } else {
        Ok(flags.to_vec())
    }
}

/// The one-line message of a stored port that another program holds.
pub(crate) fn taken_port_error(port: u16, toml: &Path, holder: &str) -> String {
    format!(
        "port {port} stored in {} is taken by {holder}; \
         run `ralphy daemon install` to choose a free port",
        toml.display()
    )
}

/// Who holds `port` on this computer: the name a Ralphy daemon gives on its
/// hello route, else "another program".
pub(crate) fn holder_of(port: u16) -> String {
    daemon_name_on(port).map_or_else(
        || "another program".to_owned(),
        |name| format!("the daemon {name}"),
    )
}

fn daemon_name_on(port: u16) -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .proxy(None)
        .build()
        .into();
    let addr = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port);
    let mut reply = agent
        .get(&format!("http://{addr}/api/peer/hello"))
        .call()
        .ok()?;
    let hello: serde_json::Value = reply.body_mut().read_json().ok()?;
    hello.get("name")?.as_str().map(str::to_owned)
}

/// The port a daemon was started with: `--port N` or `--port=N` in its
/// recorded arguments.
fn recorded_port(args: &[String]) -> Option<u16> {
    pidfile::flag_value(args, "--port")?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    fn store_with_args(a: &[&str]) -> tempfile::TempDir {
        let store = tempfile::tempdir().unwrap();
        let exe = Path::new("ralphy");
        pidfile::write_in(store.path(), std::process::id(), exe, &args(a)).unwrap();
        store
    }

    #[test]
    fn daemon_port_reads_the_recorded_port() {
        let spaced = store_with_args(&["daemon", "--port", "7300"]);
        assert_eq!(daemon_port(spaced.path()), 7300);
        let equals = store_with_args(&["daemon", "--port=7301"]);
        assert_eq!(daemon_port(equals.path()), 7301);
    }

    #[test]
    fn the_daemon_is_reached_at_its_own_address() {
        let rows = [
            (vec!["daemon"], "127.0.0.1:7300"),
            (vec!["daemon", "--bind", "0.0.0.0"], "127.0.0.1:7300"),
            (vec!["daemon", "--bind", "::"], "[::1]:7300"),
            (vec!["daemon", "--bind=100.64.0.1"], "100.64.0.1:7300"),
        ];
        for (started_with, address) in rows {
            let store = store_with_args(&started_with);
            let reached = daemon_address(store.path(), 7300);
            assert_eq!(reached.to_string(), address);
        }
    }

    #[test]
    fn daemon_port_defaults_to_7257() {
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(daemon_port(empty.path()), 7257);
        assert_eq!(recorded_port(&args(&["daemon", "--port"])), None);
        assert_eq!(recorded_port(&args(&["daemon", "--port", "x"])), None);
    }

    #[test]
    fn daemon_port_reads_the_stored_port() {
        let store = tempfile::tempdir().unwrap();
        listen::store_port(&store.path().join("daemon.toml"), 7262).unwrap();
        assert_eq!(daemon_port(store.path()), 7262);
    }

    #[test]
    fn the_taken_port_message_names_the_port_the_file_and_the_fix() {
        let msg = taken_port_error(7261, Path::new("daemon.toml"), "the daemon anvil");
        assert_eq!(
            msg,
            "port 7261 stored in daemon.toml is taken by the daemon anvil; \
             run `ralphy daemon install` to choose a free port"
        );
    }

    #[test]
    fn the_daemon_accepts_the_stored_names_unless_a_flag_names_others() {
        let store = tempfile::tempdir().unwrap();
        let toml = store.path().join("daemon.toml");
        listen::store_public_names(&toml, &args(&["a.example"])).unwrap();
        assert_eq!(allowed_hosts(&[], &toml).unwrap(), ["a.example"]);
        let flags = args(&["b.example"]);
        assert_eq!(allowed_hosts(&flags, &toml).unwrap(), flags);
    }

    #[test]
    fn the_bind_flag_wins_over_the_stored_bind() {
        let store = tempfile::tempdir().unwrap();
        let toml = store.path().join("daemon.toml");
        let flag: IpAddr = "100.64.0.1".parse().unwrap();
        assert_eq!(
            listen_bind(None, &toml).unwrap(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        listen::store_bind(&toml, IpAddr::V4(Ipv4Addr::UNSPECIFIED)).unwrap();
        assert_eq!(
            listen_bind(None, &toml).unwrap(),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        );
        assert_eq!(listen_bind(Some(flag), &toml).unwrap(), flag);
    }
}
